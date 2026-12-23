"""Makes the graph that LINGUA ships for the encoder of Nemotron 3.5 ASR Streaming 0.6B.

    python nemotron_encoder.py encoder.int8.onnx OUT.onnx

The first file is the public export of the model for sherpa-onnx, see SOURCE. The encoder takes 320 ms of sound at a
time and remembers what came before. The new graph does the same calculation with much less work for each of these
chunks. The comments say how, at the places where it happens.

The new graph holds only small constants. For the large matrices it names the places inside the first file, so it fits
this one file and no other.

Inputs and outputs are those of the export. Only the memory has another content: cache_last_channel holds keys and
values, so its last size is 2048 instead of 1024, and cache_last_time holds one vector after the other instead of one
channel after the other. Both start with zeros, as before.

The results are not equal to those of the export, because the two graphs round different groups of numbers to bytes.
They differ about as much as the results of the export do when its input gets a tiny noise.
"""

import sys
from pathlib import Path
from typing import NamedTuple

import numpy as np
import onnx
from onnx import TensorProto, helper, numpy_helper

SOURCE = "https://huggingface.co/csukuangfj2/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-320ms-int8-2026-06-11"
LICENSE = "OpenMDW-1.1"
# Operators that belong to ONNX Runtime and not to the standard.
MICROSOFT = "com.microsoft"

# A chunk of 320 ms has four new vectors of 80 ms. Each is made of eight frames of features.
CHUNK = 4
# Older vectors that the attention sees, and all vectors that it sees.
PAST = 56
SEEN = PAST + CHUNK
# Frames in a chunk. The first nine are old: the convolutions at the beginning need them once more.
FRAMES = 9 + 8 * CHUNK
BANDS = 128

LAYERS = 24
# Numbers in a vector. The attention divides them among its heads.
SIZE = 1024
HEADS = 8
HEAD_SIZE = SIZE // HEADS
# Vectors that the convolution inside a layer sees at a time.
KERNEL = 9
LANGUAGES = 128


class Weight(NamedTuple):
    """A weight of the export. Its numbers are stored as bytes."""

    quantized: np.ndarray
    scale: np.ndarray
    zero_point: np.ndarray
    # Where the bytes begin in the file.
    offset: int

    def numbers(self):
        """The numbers that the bytes stand for."""
        return (self.quantized.astype(np.float32) - self.zero_point) * self.scale


class Export:
    """The public file. The program stops with a message when something in it is not as expected."""

    def __init__(self, path):
        content = path.read_bytes()
        graph = onnx.load_from_string(content).graph
        self.file = path.name
        self.nodes = {node.name: node for node in graph.node}
        self.constants = {constant.name: constant for constant in graph.initializer}
        self.offsets, position = {}, 0
        for constant in graph.initializer:
            # The constants have the same order in the file, so each search begins where the last one ended.
            if raw := constant.raw_data:
                position = content.index(raw, position)
                self.offsets[constant.name] = position
                position += len(raw)

    def constant(self, name, shape, kind=np.float32):
        """The numbers of a constant."""
        if name not in self.constants:
            raise SystemExit(f"{self.file} has no constant {name}")
        numbers = numpy_helper.to_array(self.constants[name])
        if numbers.shape != shape or numbers.dtype != kind:
            raise SystemExit(f"{name} should be {np.dtype(kind)} {shape}, but it is {numbers.dtype} {numbers.shape}")
        return numbers

    def weight(self, part, shape):
        """The weight of a product or a convolution. Many weights have only a number as their name, so the node that
        uses the weight has to tell which one it is."""
        node = self.nodes.get(part + "/MatMul_quant") or self.nodes.get(part + "/Conv_quant")
        if node is None:
            raise SystemExit(f"{self.file} has no quantized product or convolution {part}")
        name = node.input[1]
        quantized = self.constant(name, shape, np.uint8)
        if name not in self.offsets:
            raise SystemExit(f"{self.file} does not hold {name} as plain bytes")
        scale = self.constant(name.replace("_quantized", "_scale"), ())
        zero_point = self.constant(name.replace("_quantized", "_zero_point"), (), np.uint8)
        return Weight(quantized, scale, zero_point, self.offsets[name])


class Graph:
    """The new graph while it grows. A node and its output have the same name."""

    def __init__(self, weights_file):
        self.weights_file = weights_file
        self.nodes, self.constants = [], {}

    def node(self, operator, inputs, name, outputs=None, **attributes):
        """Adds a node. Returns the name of its output, or the list of names if there are several."""
        self.nodes.append(helper.make_node(operator, inputs, outputs or [name], name, **attributes))
        return outputs or name

    def split(self, value, count, name, axis=0):
        """Cuts a value into equal parts."""
        return self.node("Split", [value], name, [f"{name}_{index}" for index in range(count)], axis=axis)

    def constant(self, name, numbers, kind=np.float32):
        """Adds a constant, unless it is there already. Returns its name."""
        self.constants.setdefault(name, numpy_helper.from_array(np.asarray(numbers, kind), name))
        return name

    def integers(self, *numbers):
        """A constant for shapes, axes and positions."""
        return self.constant("i_" + "_".join(map(str, numbers)).replace("-", "m"), numbers, np.int64)

    def reference(self, weight, name):
        """Adds a matrix whose bytes stay in the public file."""
        rows, columns = weight.quantized.shape[:2]
        matrix = TensorProto(name=name, data_type=TensorProto.UINT8, dims=[rows, columns])
        matrix.data_location = TensorProto.EXTERNAL
        for key, value in (("location", self.weights_file), ("offset", weight.offset), ("length", rows * columns)):
            matrix.external_data.add(key=key, value=str(value))
        self.constants[name] = matrix
        return name

    def product(self, vectors, weights, name, bias=None, turned=False):
        """Vectors times a matrix of the export, or times several matrices that stand side by side. `turned` means that
        rows and columns are exchanged in the file.

        As in the export the vectors become bytes first, so that whole numbers are multiplied. ONNX Runtime makes one
        operator of these nodes. It turns and joins the matrices only once, while it loads the graph."""
        parts = [f"{vectors}/{letter}" for letter in "qsz"]
        quantized, scale, zero_point = self.node("DynamicQuantizeLinear", [vectors], vectors + "/dq", parts)
        matrices = [self.reference(weight, f"{name}.w{index}") for index, weight in enumerate(weights)]
        if turned:
            matrices = [self.node("Transpose", [matrix], matrix + "/t", perm=[1, 0]) for matrix in matrices]
        matrix = self.node("Concat", matrices, name + ".w", axis=1) if len(matrices) > 1 else matrices[0]
        # Matrices that stand side by side have different scales and zero points. So every column gets its own.
        columns = [weight.quantized.shape[0 if turned else 1] for weight in weights]
        zero_points = np.repeat([weight.zero_point for weight in weights], columns)
        zero_points = self.constant(name + ".z", zero_points, np.uint8)
        result = self.node("MatMulInteger", [quantized, matrix, zero_point, zero_points], name + "/i")
        result = self.node("Cast", [result], name + "/c", to=TensorProto.FLOAT)
        scales = self.constant(name + ".s", np.repeat([weight.scale for weight in weights], columns))
        scales = self.node("Mul", [scale, scales], name + "/k")
        if bias is None:
            return self.node("Mul", [result, scales], name)
        result = self.node("Mul", [result, scales], name + "/m")
        return self.node("Add", [result, self.constant(name + ".b", bias)], name)


def normalize(graph, export, part, vectors, name):
    """Layer normalization. The export calls one of them batch_norm, but it is of the same kind as the others."""
    constants = part.replace("batch_norm", "norm")
    scale = graph.constant(constants + ".w", export.constant(part + ".weight", (SIZE,)))
    bias = graph.constant(constants + ".b", export.constant(part + ".bias", (SIZE,)))
    return graph.node("LayerNormalization", [vectors, scale, bias], name, axis=-1, epsilon=1e-5)


def swish(graph, vectors, name):
    """x * sigmoid(x) as one operator."""
    return graph.node("QuickGelu", [vectors], name, domain=MICROSOFT, alpha=1.0)


def frames_to_vectors(graph, export):
    """Convolutions halve the number of frames and bands three times. So eight frames become one vector. The weights
    are small enough to be constants of the new graph."""
    channels, halve = 256, {"strides": [2, 2], "pads": [2, 2, 1, 1]}

    def convolve(image, number, constants, name, shape, **settings):
        """`number` belongs to this step in the export, `constants` is the name of its weights in the new graph."""
        weight = export.weight(f"/pre_encode/conv/conv.{number}", shape).numbers()
        bias = export.constant(f"encoder.pre_encode.conv.{number}.bias", (channels,))
        weight = graph.constant(f"encoder.subsampling.{constants}.w", weight)
        bias = graph.constant(f"encoder.subsampling.{constants}.b", bias)
        return graph.node("Conv", [image, weight, bias], name, kernel_shape=shape[2:], **settings)

    image = graph.node("Transpose", ["audio_signal"], "pre/t", perm=[0, 2, 1])
    image = graph.node("Unsqueeze", [image, graph.integers(1)], "pre/u")
    image = convolve(image, 0, "conv_in", "pre/0", (channels, 1, 3, 3), **halve)
    image = graph.node("Relu", [image], "pre/r0")
    for index, number in enumerate((2, 5)):
        image = convolve(image, number, f"layers.{index}.depthwise_conv", f"pre/d{index}", (channels, 1, 3, 3),
                         group=channels, **halve)
        image = convolve(image, number + 1, f"layers.{index}.pointwise_conv", f"pre/p{index}",
                         (channels, channels, 1, 1))
        image = graph.node("Relu", [image], f"pre/r{index + 1}")
    # The old frames lead to two vectors in front that nobody needs.
    image = graph.node("Slice", [image, graph.integers(2), graph.integers(2 + CHUNK), graph.integers(2)], "pre/s")
    image = graph.node("Transpose", [image], "pre/t2", perm=[0, 2, 1, 3])
    # 17 of the 128 bands are left.
    vectors = graph.node("Reshape", [image, graph.integers(CHUNK, 17 * channels)], "pre/f")
    weight = export.weight("/pre_encode/out", (17 * channels, SIZE))
    return graph.product(vectors, [weight], "pre/linear", export.constant("encoder.pre_encode.out.bias", (SIZE,)))


def hide_missing_past(graph):
    """In the first seconds the memory is not full, and its first places are empty. A very low score keeps the attention
    away from them. The export has many more masks, for chunks that are not full and for several recordings at once.
    Here every chunk is full, so this one mask is enough."""
    missing = graph.node("Sub", [graph.constant("left", [PAST], np.int64), "cache_last_channel_len"], "mask/n")
    hidden = graph.node("Less", [graph.constant("range", range(SEEN), np.int64), missing], "mask/l")
    return graph.node("Where", [hidden, graph.constant("low", [-10000]), graph.constant("zero", [0])], "mask")


def feed_forward(graph, export, layer, part, vectors):
    """Two products that work on every vector alone."""
    name, half = f"l{layer}/{part}", graph.constant("half", [0.5])
    first = export.weight(f"/layers.{layer}/{part}/linear1", (SIZE, 4 * SIZE))
    second = export.weight(f"/layers.{layer}/{part}/linear2", (4 * SIZE, SIZE))
    result = normalize(graph, export, f"encoder.layers.{layer}.norm_{part}", vectors, name + "/n")
    result = swish(graph, graph.product(result, [first], name + "/1"), name + "/a")
    result = graph.product(result, [second], name + "/2")
    return graph.node("Add", [vectors, graph.node("Mul", [result, half], name + "/h")], name)


def distance_keys(export, layer):
    """The attention also looks at the distance between two vectors, which goes from 59 down to -3. Each distance has a
    key. The export computes these keys again for every chunk, but they never change. So they are constants here.

    This calculates with 64 bits and rounds at the end. With 32 bits the last digits would depend on the processor and
    on how many threads NumPy uses, and the graph would have another checksum on every computer."""
    distances = np.arange(SEEN - 1, -CHUNK, -1)[:, None]
    angles = distances / 10000.0 ** (np.arange(0, SIZE, 2) / SIZE)
    table = np.stack([np.sin(angles), np.cos(angles)], axis=-1).reshape(-1, SIZE)
    keys = table @ export.weight(f"/layers.{layer}/self_attn/linear_pos", (SIZE, SIZE)).numbers()
    return keys.reshape(-1, HEADS, HEAD_SIZE).transpose(1, 2, 0)[None]


def places_of_pairs():
    """With distance_keys every new vector gets one score for each distance. When all these scores stand in one line,
    this table tells where the score for a new vector (row) and a vector that it sees (column) is."""
    new, seen = np.arange(CHUNK)[:, None], np.arange(SEEN)
    distance, longest = PAST + new - seen, SEEN - 1
    return new * (longest + CHUNK) + longest - distance


def attention_shares(graph, export, layer, query, keys, mask):
    """How much every new vector takes from each vector that it sees. Content and distance decide about it, as in
    Transformer-XL."""
    name = f"l{layer}/att"

    def add_bias(letter):
        bias = export.constant(f"encoder.layers.{layer}.self_attn.pos_bias_{letter}", (HEADS, HEAD_SIZE))
        bias = graph.constant(f"l{layer}/{letter}", bias[None, :, None])
        return graph.node("Add", [query, bias], f"{name}/q{letter}")

    content, distance = add_bias("u"), add_bias("v")
    settings = {"domain": MICROSOFT, "alpha": 1 / HEAD_SIZE**0.5}
    content = graph.node("FusedMatMul", [content, keys], name + "/ac", transB=1, **settings)
    every_distance = graph.constant(f"l{layer}/places", distance_keys(export, layer))
    distance = graph.node("FusedMatMul", [distance, every_distance], name + "/bd", **settings)
    distance = graph.node("Reshape", [distance, graph.integers(1, HEADS, -1)], name + "/f")
    pairs = graph.constant("shift", places_of_pairs(), np.int64)
    distance = graph.node("Gather", [distance, pairs], name + "/g", axis=2)
    scores = graph.node("Add", [content, distance], name + "/sum")
    scores = graph.node("Add", [scores, mask], name + "/m")
    return graph.node("Softmax", [scores], name + "/p", axis=-1)


def attention(graph, export, layer, vectors, past_keys, past_values, mask):
    """Every new vector collects something from all vectors that it sees. Returns the vectors, and the keys and values
    for the memory."""
    name, part = f"l{layer}/att", f"/layers.{layer}/self_attn"
    result = normalize(graph, export, f"encoder.layers.{layer}.norm_self_att", vectors, name + "/n")
    # The matrices for query, key and value stand side by side, so one product makes all three.
    weights = [export.weight(f"{part}/linear_{letter}", (SIZE, SIZE)) for letter in "qkv"]
    result = graph.product(result, weights, name + "/qkv")
    result = graph.node("Reshape", [result, graph.integers(CHUNK, 3, HEADS, HEAD_SIZE)], name + "/r")
    result = graph.node("Transpose", [result], name + "/t", perm=[1, 2, 0, 3])
    query, keys, values = graph.split(result, 3, name + "/s")

    # The memory holds keys and values, so only those of the four new vectors have to be computed. The export remembers
    # the vectors from which they are made, and computes the keys and values of all 60 vectors for every chunk.
    keys = graph.node("Concat", [past_keys, keys], name + "/k", axis=2)
    values = graph.node("Concat", [past_values, values], name + "/v", axis=2)
    newest = [graph.integers(CHUNK), graph.integers(SEEN), graph.integers(2)]
    memory = [graph.node("Slice", [state, *newest], state + "/keep") for state in (keys, values)]

    shares = attention_shares(graph, export, layer, query, keys, mask)
    result = graph.node("MatMul", [shares, values], name + "/o")
    result = graph.node("Transpose", [result], name + "/ot", perm=[0, 2, 1, 3])
    result = graph.node("Reshape", [result, graph.integers(CHUNK, SIZE)], name + "/or")
    result = graph.product(result, [export.weight(part + "/linear_out", (SIZE, SIZE))], name + "/out")
    return graph.node("Add", [vectors, result], name), memory


def convolution(graph, export, layer, vectors, past, windows):
    """Mixes every new vector with the eight vectors before it. Returns the vectors, and the newest eight for the
    memory."""
    name, part = f"l{layer}/conv", f"/layers.{layer}/conv"
    result = normalize(graph, export, f"encoder.layers.{layer}.norm_conv", vectors, name + "/n")
    # A convolution that looks at one vector at a time is a product with a turned matrix.
    weight = export.weight(part + "/pointwise_conv1", (2 * SIZE, SIZE, 1))
    result = graph.product(result, [weight], name + "/1", turned=True)
    result, gate = graph.split(result, 2, name + "/s", axis=1)
    result = graph.node("Mul", [result, graph.node("Sigmoid", [gate], name + "/g")], name + "/glu")
    past = graph.node("Squeeze", [past, graph.integers(0)], name + "/c")
    result = graph.node("Concat", [past, result], name + "/x", axis=0)
    newest = [graph.integers(CHUNK), graph.integers(CHUNK + KERNEL - 1), graph.integers(0)]
    memory = graph.node("Slice", [result, *newest], name + "/keep")
    memory = graph.node("Unsqueeze", [memory, graph.integers(0)], name + "/keep1")

    # In this convolution every channel has a kernel of its own. So the graph multiplies the nine vectors up to each
    # new one with the nine rows of the kernels, and adds them up. The export uses an operator for convolutions. That
    # wants channels before time, so the export has to transpose the vectors before it and after it.
    result = graph.node("Gather", [result, windows], name + "/w", axis=0)
    kernels = export.weight(part + "/depthwise_conv", (SIZE, 1, KERNEL)).numbers().transpose(1, 2, 0)
    result = graph.node("Mul", [result, graph.constant(f"l{layer}/kernel", kernels)], name + "/m")
    result = graph.node("ReduceSum", [result, graph.integers(1)], name + "/d", keepdims=0)

    result = normalize(graph, export, f"encoder.layers.{layer}.conv.batch_norm", result, name + "/n2")
    weight = export.weight(part + "/pointwise_conv2", (SIZE, SIZE, 1))
    result = graph.product(swish(graph, result, name + "/a"), [weight], name + "/2", turned=True)
    return graph.node("Add", [vectors, result], name), memory


def tell_language(graph, export, vectors):
    """The export puts 128 numbers behind every vector: a one at the place of the language, and zeros. In the product
    they do nothing but add one of the last 128 rows of the matrix. So the new graph takes this row out of a table,
    which has the bias in it too."""
    weight = export.weight("/prompt_kernel/prompt_kernel.0", (SIZE + LANGUAGES, 2 * SIZE))
    table = weight.numbers()[SIZE:] + export.constant("prompt_kernel.0.bias", (2 * SIZE,))
    # The file holds row after row, so the rows for the vector itself begin where the matrix begins.
    weight = weight._replace(quantized=weight.quantized[:SIZE])
    result = graph.product(vectors, [weight], "lang/1")
    language = graph.node("Gather", [graph.constant("lang.table", table), "prompt_index"], "lang/g", axis=0)
    result = graph.node("Relu", [graph.node("Add", [result, language], "lang/b")], "lang/r")
    weight = export.weight("/prompt_kernel/prompt_kernel.2", (2 * SIZE, SIZE))
    return graph.product(result, [weight], "lang/2", export.constant("prompt_kernel.2.bias", (SIZE,)))


def build(graph, export):
    """Adds everything between the inputs and the outputs."""
    vectors = frames_to_vectors(graph, export)
    mask = hide_missing_past(graph)
    # The memory has keys and values of each layer by turns, and for each convolution the eight vectors before the
    # chunk. These are stored one after the other, so nothing has to be transposed.
    states = graph.node("Reshape", ["cache_last_channel", graph.integers(2 * LAYERS, HEADS, PAST, HEAD_SIZE)], "kv/r")
    states = graph.split(states, 2 * LAYERS, "kv")
    past = graph.node("Reshape", ["cache_last_time", graph.integers(LAYERS, KERNEL - 1, SIZE)], "cv/r")
    past = graph.split(past, LAYERS, "cv")
    # The places of the nine vectors that the convolution sees for each new vector.
    windows = graph.constant("frames", np.arange(CHUNK)[:, None] + np.arange(KERNEL), np.int64)

    next_states, next_past = [], []
    for layer in range(LAYERS):
        vectors = feed_forward(graph, export, layer, "feed_forward1", vectors)
        keys, values = states[2 * layer], states[2 * layer + 1]
        vectors, memory = attention(graph, export, layer, vectors, keys, values, mask)
        next_states += memory
        vectors, memory = convolution(graph, export, layer, vectors, past[layer], windows)
        next_past.append(memory)
        vectors = feed_forward(graph, export, layer, "feed_forward2", vectors)
        vectors = normalize(graph, export, f"encoder.layers.{layer}.norm_out", vectors, f"l{layer}/out")
    vectors = tell_language(graph, export, vectors)

    vectors = graph.node("Transpose", [vectors], "end/t", perm=[1, 0])
    graph.node("Unsqueeze", [vectors, graph.integers(0)], "outputs")
    graph.node("Identity", [graph.integers(CHUNK)], "encoded_lengths")
    states = graph.node("Concat", next_states, "end/kv", axis=0)
    graph.node("Reshape", [states, graph.integers(1, LAYERS, PAST, 2 * SIZE)], "cache_last_channel_next")
    past = graph.node("Concat", next_past, "end/cv", axis=0)
    graph.node("Reshape", [past, graph.integers(1, LAYERS, SIZE, KERNEL - 1)], "cache_last_time_next")
    length = graph.node("Add", ["cache_last_channel_len", graph.integers(CHUNK)], "end/n")
    graph.node("Min", [length, graph.integers(PAST)], "cache_last_channel_next_len")


def make_model(graph):
    """Adds inputs, outputs and origin. All sizes are fixed, so no node has to compute a shape. Many nodes of the export
    do nothing else."""

    def numbers(name, *shape):
        return helper.make_tensor_value_info(name, TensorProto.FLOAT, shape)

    def count(name):
        return helper.make_tensor_value_info(name, TensorProto.INT64, [1])

    states, past = (1, LAYERS, PAST, 2 * SIZE), (1, LAYERS, SIZE, KERNEL - 1)
    # Nothing uses `length`, because every chunk is full. It is there for programs that know the export.
    inputs = [numbers("audio_signal", 1, BANDS, FRAMES), count("length"), numbers("cache_last_channel", *states),
              numbers("cache_last_time", *past), count("cache_last_channel_len"), count("prompt_index")]
    outputs = [numbers("outputs", 1, SIZE, CHUNK), count("encoded_lengths"),
               numbers("cache_last_channel_next", *states), numbers("cache_last_time_next", *past),
               count("cache_last_channel_next_len")]
    constants = list(graph.constants.values())
    model = helper.make_model(
        helper.make_graph(graph.nodes, "nemotron-streaming-encoder", inputs, outputs, constants),
        opset_imports=[helper.make_opsetid("", 17), helper.make_opsetid(MICROSOFT, 1)],
        ir_version=8,
        producer_name="LINGUA",
    )
    helper.set_model_props(model, {"source": SOURCE, "license": LICENSE})
    return model


def main(source, out):
    graph = Graph(source.name)
    build(graph, Export(source))
    onnx.save(make_model(graph), out)
    print(f"{len(graph.nodes)} nodes, {out.stat().st_size} bytes written")


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))

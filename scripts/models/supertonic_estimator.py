"""Makes the graph that LINGUA ships for the vector estimator of Supertonic 3. README.md says why.

    python supertonic_estimator.py INSTALLED/vector_estimator.int8.onnx OUT.onnx

The new graph has the same inputs and the same output as the installed one, and it contains no weights:
it names their places inside the installed file.
"""

import sys
from pathlib import Path

import onnx
from onnx import TensorProto, helper

MASKS = {"latent_mask", "text_mask"}
# Smaller constants, for example the shapes of the attention, stay inside the graph.
SMALLEST_REFERENCE = 256


def remove_masks(graph):
    """LINGUA speaks one line at a time and never pads it, so both masks are all ones: a product with one of
    them changes nothing, and no place is ever hidden. The lengths, which come from the masks, stay."""
    masks, hidden, instead = set(MASKS), set(), {}
    for node in graph.node:
        node.input[:] = [instead.get(name, name) for name in node.input]
        inputs, output = list(node.input), node.output[0]
        if node.op_type in ("Tile", "Transpose", "Unsqueeze") and inputs[0] in masks:
            masks.add(output)
        elif node.op_type == "Mul" and masks & set(inputs) and output != graph.output[0].name:
            instead[output] = next(name for name in inputs if name not in masks)
        elif node.op_type == "Equal" and masks & set(inputs) or node.op_type == "Cast" and inputs[0] in hidden:
            hidden.add(output)
        elif node.op_type == "Where" and inputs[0] in hidden:
            instead[output] = inputs[2]
    drop_unused(graph)
    return len(instead)


def use_matrix_products(graph):
    """A convolution with kernel 1 is a matrix product. ONNX Runtime packs the matrix of a product once, while it
    loads, and shares the work better between threads."""
    constants = {constant.name: constant for constant in graph.initializer}
    unpacked = {node.output[0]: node.input[0] for node in graph.node if node.op_type == "DequantizeLinear"}
    nodes, count = [], 0
    for node in graph.node:
        weight = constants.get(unpacked.get(node.input[1], node.input[1])) if node.op_type == "Conv" else None
        settings = {a.name: helper.get_attribute_value(a) for a in node.attribute}
        if weight is None or list(weight.dims[2:]) != [1] or settings.get("group", 1) != 1:
            nodes.append(node)
            continue
        # [out, in, 1] becomes [out, in]. The bytes stay the same, so the installed file still fits.
        del weight.dims[2]
        output = node.output[0]
        product = output + "/product"
        nodes.append(helper.make_node("Transpose", [node.input[0]], [output + "/turned"], perm=[0, 2, 1]))
        nodes.append(helper.make_node("FusedMatMul", [output + "/turned", node.input[1]], [product],
                                      domain="com.microsoft", transB=1))
        if len(node.input) > 2:
            nodes.append(helper.make_node("Add", [product, node.input[2]], [output + "/sum"]))
            product = output + "/sum"
        nodes.append(helper.make_node("Transpose", [product], [output], perm=[0, 2, 1]))
        count += 1
    del graph.node[:]
    graph.node.extend(nodes)
    return count


def drop_unused(graph):
    """Leaves out what does not lead to the output any more."""
    needed = {output.name for output in graph.output}
    nodes = []
    for node in reversed(graph.node):
        if needed & set(node.output):
            needed.update(node.input)
            nodes.append(node)
    constants = [constant for constant in graph.initializer if constant.name in needed]
    del graph.node[:], graph.initializer[:], graph.value_info[:]
    graph.node.extend(reversed(nodes))
    graph.initializer.extend(constants)


def refer_to_weights(graph, installed):
    """Replaces every larger constant by its place inside the installed file."""
    content, count = installed.read_bytes(), 0
    for constant in graph.initializer:
        data = constant.raw_data
        if len(data) < SMALLEST_REFERENCE:
            continue
        offset = content.find(data)
        if offset < 0:
            raise SystemExit(f"{constant.name} is not in {installed}")
        constant.ClearField("raw_data")
        constant.data_location = TensorProto.EXTERNAL
        for key, value in (("location", installed.name), ("offset", offset), ("length", len(data))):
            constant.external_data.add(key=key, value=str(value))
        count += len(data)
    return count


def main(installed, out):
    model = onnx.load(installed)
    masks = remove_masks(model.graph)
    products = use_matrix_products(model.graph)
    weights = refer_to_weights(model.graph, installed)
    model.opset_import.append(helper.make_opsetid("com.microsoft", 1))
    model.doc_string = "Changed for LINGUA from vector_estimator.int8.onnx of Supertonic 3, whose weights it needs."
    onnx.save(model, out)
    print(f"{masks} products with a mask left out, {products} convolutions changed, "
          f"{weights} bytes of weights stay in {installed.name}, {out.stat().st_size} bytes written")


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))

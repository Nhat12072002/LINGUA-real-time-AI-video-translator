//! Mandarin in the letters of the Chinese Paradee voices.
//!
//! The voices learned from sentences that misaki wrote in sounds, so the rules have to be the same:
//! which words belong together, and how tones change next to each other. They follow the `ToneSandhi`
//! class of misaki and PaddleSpeech and the makers' own version in the repository
//! `greenerdalii/paradee-zh-8m-bilingual` (all Apache-2.0). Unlike them, this code does not guess
//! which unknown letters form a name.

use super::chinese_words::{ChineseWords, Reading};
use super::{Signs, Sounds, in_words, plain, vietnamese_names, write, written_out};
use crate::onnx;
use crate::speech::icu;
use std::path::Path;
use std::sync::Arc;

pub struct Chinese {
    words: ChineseWords,
}

struct Word {
    letters: Vec<char>,
    /// In the letters of the jieba dictionary: "n" for a noun, "v" for a verb.
    kind: String,
}

const SIGNS: Signs = Signs { and: "和", percent: "百分号", plus: "加", at: "艾特" };

/// Words whose last syllable is light.
const LIGHT: &str = "\
    麻烦 麻利 鸳鸯 高粱 骨头 骆驼 马虎 首饰 馒头 馄饨 风筝 难为 队伍 阔气 闺女 门道 锄头 铺盖 铃铛 铁匠 钥匙 \
    里脊 里头 部分 那么 道士 造化 迷糊 连累 这么 这个 运气 过去 软和 转悠 踏实 跳蚤 跟头 趔趄 财主 豆腐 讲究 \
    记性 记号 认识 规矩 见识 裁缝 补丁 衣裳 衣服 衙门 街坊 行李 行当 蛤蟆 蘑菇 薄荷 葫芦 葡萄 萝卜 荸荠 苗条 \
    苗头 苍蝇 芝麻 舒服 舒坦 舌头 自在 膏药 脾气 脑袋 脊梁 能耐 胳膊 胭脂 胡萝 胡琴 胡同 聪明 耽误 耽搁 耷拉 \
    耳朵 老爷 老实 老婆 戏弄 将军 翻腾 罗嗦 罐头 编辑 结实 红火 累赘 糨糊 糊涂 精神 粮食 簸箕 篱笆 算计 算盘 \
    答应 笤帚 笑语 笑话 窟窿 窝囊 窗户 稳当 稀罕 称呼 秧歌 秀气 秀才 福气 祖宗 砚台 码头 石榴 石头 石匠 知识 \
    眼睛 眯缝 眨巴 眉毛 相声 盘算 白净 痢疾 痛快 疟疾 疙瘩 疏忽 畜生 生意 甘蔗 琵琶 琢磨 琉璃 玻璃 玫瑰 玄乎 \
    狐狸 状元 特务 牲口 牙碜 牌楼 爽快 爱人 热闹 烧饼 烟筒 烂糊 点心 炊帚 灯笼 火候 漂亮 滑溜 溜达 温和 清楚 \
    消息 浪头 活泼 比方 正经 欺负 模糊 槟榔 棺材 棒槌 棉花 核桃 栅栏 柴火 架势 枕头 枇杷 机灵 本事 木头 木匠 \
    朋友 月饼 月亮 暖和 明白 时候 新鲜 故事 收拾 收成 提防 挖苦 挑剔 指甲 指头 拾掇 拳头 拨弄 招牌 招呼 抬举 \
    护士 折腾 扫帚 打量 打算 打扮 打听 打发 扎实 扁担 戒指 懒得 意识 意思 悟性 怪物 思量 怎么 念头 念叨 别人 \
    快活 忙活 志气 心思 得罪 张罗 弟兄 开通 应酬 庄稼 干事 帮手 帐篷 希罕 师父 师傅 巴结 巴掌 差事 工夫 岁数 \
    屁股 尾巴 少爷 小气 小伙 将就 对头 对付 寡妇 家伙 客气 实在 官司 学问 字号 嫁妆 媳妇 媒人 婆家 娘家 委屈 \
    姑娘 姐夫 妯娌 妥当 妖精 奴才 女婿 头发 太阳 大爷 大方 大意 大夫 多少 多么 外甥 壮实 地道 地方 在乎 困难 \
    嘴巴 嘱咐 嘟囔 嘀咕 喜欢 喇嘛 喇叭 商量 唾沫 哑巴 哈欠 哆嗦 咳嗽 和尚 告诉 告示 含糊 吓唬 后头 名字 名堂 \
    合同 吆喝 叫唤 口袋 厚道 厉害 千斤 包袱 包涵 匀称 勤快 动静 动弹 功夫 力气 前头 刺猬 刺激 别扭 利落 利索 \
    利害 分析 出息 凑合 凉快 冷战 冤枉 冒失 养活 关系 先生 兄弟 便宜 使唤 佩服 作坊 体面 位置 似的 伙计 休息 \
    什么 人家 亲戚 亲家 交情 云彩 事情 买卖 主意 丫头 丧气 两口 东西 东家 世故 不由 下水 下巴 上头 上司 丈夫 \
    丈人 一辈 那个 菩萨 父亲 母亲 咕噜 邋遢 费用 冤家 甜头 介绍 荒唐 大人 泥鳅 幸福 熟悉 计划 扑腾 蜡烛 姥爷 \
    照顾 喉咙 吉他 弄堂 蚂蚱 凤凰 拖沓 寒碜 糟蹋 倒腾 报复 逻辑 盘缠 喽啰 牢骚 咖喱 扫把 惦记";

/// Words whose last syllable looks light and is not.
const NOT_LIGHT: &str = "\
    男子 女子 分子 原子 量子 莲子 石子 瓜子 电子 人人 虎虎 幺幺 干嘛 学子 哈哈 数数 袅袅 局地 以下 娃哈哈 \
    花花草草 留得 耕地 想想 熙熙 攘攘 卵子 死死 冉冉 恳恳 佼佼 吵吵 打打 考考 整整 莘莘 落地 算子 家家户户 青青";

/// Words in which 儿 is a syllable of its own.
const OWN_SYLLABLE: &str = "\
    虐儿 为儿 护儿 瞒儿 救儿 替儿 有儿 一儿 我儿 俺儿 妻儿 拐儿 聋儿 乞儿 患儿 幼儿 孤儿 婴儿 婴幼儿 连体儿 \
    脑瘫儿 流浪儿 体弱儿 混血儿 蜜雪儿 舫儿 祖儿 美儿 应采儿 可儿 侄儿 孙儿 侄孙儿 女儿 男儿 红孩儿 花儿 虫儿 \
    马儿 鸟儿 猪儿 猫儿 狗儿 少儿";

/// Words in which 儿 only colours the syllable before it, although their kind says otherwise.
const COLOURED: &[&str] = &["小院儿", "胡同儿", "范儿", "老汉儿", "撒欢儿", "寻老礼儿", "妥妥儿", "媳妇儿"];

const NUMBERS: &str = "〇零一二三四五六七八九十百千万亿两半";

/// How the voices write the end of a syllable. Letters outside of Bopomofo stand for groups of sounds.
const ENDS: &[(&str, &str)] = &[
    ("a", "ㄚ"),
    ("o", "ㄛ"),
    ("e", "ㄜ"),
    ("ie", "ㄝ"),
    ("ai", "ㄞ"),
    ("ei", "ㄟ"),
    ("ao", "ㄠ"),
    ("ou", "ㄡ"),
    ("an", "ㄢ"),
    ("en", "ㄣ"),
    ("ang", "ㄤ"),
    ("eng", "ㄥ"),
    ("er", "ㄦ"),
    ("i", "ㄧ"),
    ("u", "ㄨ"),
    ("v", "ㄩ"),
    ("n", "ㄋ"),
    ("m", "ㄇ"),
    ("ve", "月"),
    ("ia", "压"),
    ("ian", "言"),
    ("iang", "阳"),
    ("iao", "要"),
    ("in", "阴"),
    ("ing", "应"),
    ("iong", "用"),
    ("iou", "又"),
    ("ong", "中"),
    ("ua", "穵"),
    ("uai", "外"),
    ("uan", "万"),
    ("uang", "王"),
    ("uei", "为"),
    ("uen", "文"),
    ("ueng", "瓮"),
    ("uo", "我"),
    ("van", "元"),
    ("vn", "云"),
];

const INITIALS: &[(&str, &str)] = &[
    ("b", "ㄅ"),
    ("p", "ㄆ"),
    ("m", "ㄇ"),
    ("f", "ㄈ"),
    ("d", "ㄉ"),
    ("t", "ㄊ"),
    ("n", "ㄋ"),
    ("l", "ㄌ"),
    ("g", "ㄍ"),
    ("k", "ㄎ"),
    ("h", "ㄏ"),
    ("j", "ㄐ"),
    ("q", "ㄑ"),
    ("x", "ㄒ"),
    ("zh", "ㄓ"),
    ("ch", "ㄔ"),
    ("sh", "ㄕ"),
    ("r", "ㄖ"),
    ("z", "ㄗ"),
    ("c", "ㄘ"),
    ("s", "ㄙ"),
];

impl Sounds for Chinese {
    fn of(&self, text: &str) -> String {
        let text = written_out(&icu::simplify(text), &SIGNS, |_, _| None);
        write(&in_words(&text, "zh"), |word| self.run(word))
    }
}

impl Chinese {
    pub fn read(folder: &Path) -> onnx::Result<Arc<dyn Sounds>> {
        Ok(Arc::new(Self { words: ChineseWords::read(&folder.join("paradee_g2p.bin"))? }))
    }

    /// Letters without a sign between them. Chinese and English can follow each other.
    fn run(&self, run: &str) -> String {
        let letters: Vec<char> = run.chars().collect();
        let parts = letters.chunk_by(|a, b| is_chinese(*a) == is_chinese(*b));
        let sounds = parts.map(|part| if is_chinese(part[0]) { self.chinese(part) } else { self.english(part) });
        sounds.filter(|sounds| !sounds.is_empty()).collect::<Vec<_>>().join(" ")
    }

    fn english(&self, letters: &[char]) -> String {
        let word: String = letters.iter().collect();
        if vietnamese_names::is_vietnamese(&word)
            && let Some(name) = vietnamese_names::sounds(&word)
        {
            return name;
        }
        let lower = plain(&word, "").replace('\'', "");
        self.words.english(&word).or_else(|| self.words.english(&lower)).unwrap_or_else(|| {
            super::spell(&lower, |letter| self.words.english_letter(letter.chars().next()?).map(str::to_owned))
        })
    }

    fn chinese(&self, letters: &[char]) -> String {
        let words = self.join(self.cut(letters));
        let sounds = words.iter().enumerate().map(|(at, word)| {
            // "我们得走" and "还得走": behind a pronoun or an adverb, 得 means "must".
            let must = |before: &Word| before.kind.starts_with(['r', 'd']);
            if word.letters == ['得'] && at > 0 && must(&words[at - 1]) { "ㄉㄟ3".into() } else { self.word(word) }
        });
        sounds.filter(|sounds| !sounds.is_empty()).collect::<Vec<_>>().join("/")
    }

    /// The most common words that make up the letters.
    fn cut<'a>(&self, letters: &'a [char]) -> Vec<&'a [char]> {
        // For every position, counted from the end: how likely the rest is, and the length of its first word.
        let mut best = vec![(0.0, 0); letters.len() + 1];
        for start in (0..letters.len()).rev() {
            let mut words = self.words.words(&letters[start..]);
            if words.is_empty() {
                words.push((1, self.words.common(1.0)));
            }
            let rated = words.into_iter().map(|(length, common)| (common + best[start + length].0, length));
            best[start] = rated.max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).unwrap_or((0.0, 1));
        }
        let mut words = vec![];
        let mut rest = letters;
        while !rest.is_empty() {
            let (word, after) = rest.split_at(best[letters.len() - rest.len()].1);
            words.push(word);
            rest = after;
        }
        words
    }

    /// Joins words that change the tones of each other.
    fn join(&self, words: Vec<&[char]>) -> Vec<Word> {
        let mut joined: Vec<Word> = vec![];
        let mut rest = words.into_iter().peekable();
        while let Some(letters) = rest.next() {
            let next = Word { letters: letters.to_vec(), kind: self.kind(letters).into() };
            match joined.last_mut() {
                // "不" and "去", and "看", "一" and "看".
                Some(last) if last.letters == ['不'] => {
                    last.letters.extend(letters);
                    last.kind = next.kind;
                }
                Some(last)
                    if letters == ['一'] && last.kind == "v" && rest.peek() == Some(&last.letters.as_slice()) =>
                {
                    last.letters.extend(letters);
                    last.letters.extend(rest.next().unwrap_or_default());
                }
                // "一" and "个", "看" and "看", "花" and "儿".
                Some(last) if last.letters == ['一'] || last.letters == letters || letters == ['儿'] => {
                    last.letters.extend(letters);
                }
                _ => joined.push(next),
            }
        }
        // Two short words that meet in two third tones.
        let mut out: Vec<Word> = vec![];
        let mut just_joined = false;
        for word in joined {
            if let Some(last) = out.last_mut()
                && !just_joined
                && last.letters.len() + word.letters.len() <= 3
                && !matches!(last.letters[..], [a, b] if a == b)
                && self.readings(&last.letters).last().is_some_and(|(_, reading)| reading.tone == 3)
                && self.readings(&word.letters).first().is_some_and(|(_, reading)| reading.tone == 3)
            {
                last.letters.extend(word.letters);
                just_joined = true;
            } else {
                out.push(word);
                just_joined = false;
            }
        }
        out
    }

    fn kind(&self, letters: &[char]) -> &str {
        self.words.kind(&letters.iter().collect::<String>()).unwrap_or("x")
    }

    fn word(&self, word: &Word) -> String {
        let mut readings = self.readings(&word.letters);
        // Letters without a reading are silent, and the rules must not see them.
        let letters: Vec<char> = readings.iter().map(|(letter, _)| *letter).collect();
        let mut tones: Vec<u8> = readings.iter().map(|(_, reading)| reading.tone).collect();
        if letters.is_empty() {
            return String::new();
        }
        let first = if letters.len() == word.letters.len() { self.first_part(&letters) } else { letters.len() };
        change_tones(&letters, &word.kind, first, &mut tones);

        let coloured = colours(&letters, &word.kind);
        if coloured {
            readings.pop();
        }
        let mut out = String::new();
        let last = readings.len().saturating_sub(1);
        for (at, ((_, reading), tone)) in readings.iter().zip(tones).enumerate() {
            write_syllable(&mut out, reading, tone, coloured && at == last);
        }
        out
    }

    /// The letters that can be read, each with its reading.
    fn readings(&self, letters: &[char]) -> Vec<(char, Reading)> {
        let mut out = vec![];
        let mut rest = letters;
        while let Some(letter) = rest.first() {
            let readings = self.words.phrase(rest).or_else(|| Some(vec![self.words.letter(*letter)?]));
            let (read, after) = rest.split_at(readings.as_ref().map_or(1, Vec::len));
            out.extend(read.iter().copied().zip(readings.unwrap_or_default()));
            rest = after;
        }
        for (letter, reading) in &mut out {
            if *letter == '嗯' {
                *reading = Reading { initial: String::new(), end: "n".into(), tone: 2 };
            }
        }
        out
    }

    /// How many letters the first part of a word has: "展览" in "展览馆".
    fn first_part(&self, word: &[char]) -> usize {
        // The shortest word inside of it counts, and of several the first one.
        let mut start = 0;
        let mut shortest = (word.len(), 0);
        for part in self.cut(word) {
            if part.len() < shortest.0 {
                shortest = (part.len(), start);
            }
            let pair = |at: &usize| self.words.words(&part[*at..]).iter().any(|(length, _)| *length == 2);
            if part.len() > 2
                && shortest.0 > 2
                && let Some(at) = (0..part.len() - 1).find(pair)
            {
                shortest = (2, start + at);
            }
            start += part.len();
        }
        match shortest {
            (length, 0) => length,
            (length, _) => word.len() - length,
        }
    }
}

/// How tones change in a word. `first` is the number of letters in its first part.
fn change_tones(word: &[char], kind: &str, first: usize, tones: &mut [u8]) {
    // 不 rises before a falling tone, and is light in "行不行".
    if let [_, '不', _] = word {
        tones[1] = 5;
    } else {
        for at in 1..word.len() {
            if word[at - 1] == '不' && tones[at] == 4 {
                tones[at - 1] = 2;
            }
        }
    }
    // 一 as well. Before other tones it falls, but not in numbers.
    if !word.iter().all(|letter| NUMBERS.contains(*letter)) {
        match word {
            [a, '一', b] if a == b => tones[1] = 5,
            ['第', '一', ..] => tones[1] = 1,
            _ => {
                for at in 1..word.len() {
                    if word[at - 1] == '一' {
                        tones[at - 1] = if matches!(tones[at], 4 | 5) { 2 } else { 4 };
                    }
                }
            }
        }
    }
    light_tones(word, kind, first, tones);
    third_tones(first, tones);
}

fn light_tones(word: &[char], kind: &str, first: usize, tones: &mut [u8]) {
    let is_in = |list: &str, word: &[char]| {
        let word: String = word.iter().collect();
        list.split_whitespace().any(|entry| entry == word)
    };
    let (Some(last), false) = (word.last(), is_in(NOT_LIGHT, word)) else { return };
    if kind.starts_with(['n', 'v', 'a']) {
        for at in 1..word.len() {
            if word[at] == word[at - 1] {
                tones[at] = 5;
            }
        }
    }
    let end = word.len() - 1;
    let before = end.checked_sub(1).map(|at| word[at]);
    let counted = |letter: char| NUMBERS.contains(letter) || "几有两半多各整每做是".contains(letter);
    let measure = word.iter().position(|letter| *letter == '个');
    let ends_light = |word: &[char]| is_in(LIGHT, word) || is_in(LIGHT, &word[word.len().saturating_sub(2)..]);
    if "吧呢啊呐噻嘛吖嗨哦哒滴哩哟喽啰耶喔诶的地得".contains(*last)
        || before.is_none() && "了着过".contains(*last) && matches!(kind, "ul" | "uz" | "ug")
        || before.is_some() && "们子".contains(*last) && matches!(kind, "r" | "n")
        || before.is_some() && "上下".contains(*last) && matches!(kind, "s" | "l" | "f")
        || "来去".contains(*last) && before.is_some_and(|before| "上下进出回过起开".contains(before))
    {
        tones[end] = 5;
    } else if let Some(at) = measure.filter(|at| word.len() == 1 || *at > 0 && counted(word[at - 1])) {
        tones[at] = 5;
    } else if ends_light(word) {
        tones[end] = 5;
    }
    let (start, rest) = word.split_at(first);
    if !start.is_empty() && ends_light(start) {
        tones[first - 1] = 5;
    }
    if !rest.is_empty() && ends_light(rest) {
        tones[end] = 5;
    }
}

/// Of two third tones in a row the first one rises.
fn third_tones(first: usize, tones: &mut [u8]) {
    match tones {
        [a @ 3, 3] => *a = 2,
        [a @ 3, b @ 3, 3] if first == 2 => (*a, *b) = (2, 2),
        [_, b @ 3, 3] if first == 1 => *b = 2,
        [a @ 3, 3, 1 | 2 | 4 | 5] if first < 3 => *a = 2,
        [a, b, c, d] => {
            if (*a, *b) == (3, 3) {
                *a = 2;
            }
            if (*c, *d) == (3, 3) {
                *c = 2;
            }
        }
        _ => {}
    }
}

/// Whether 儿 at the end only colours the syllable before it.
fn colours(word: &[char], kind: &str) -> bool {
    let [.., before, '儿'] = word else { return false };
    let is_in = |word: &str| OWN_SYLLABLE.split_whitespace().any(|entry| entry == word);
    let whole: String = word.iter().collect();
    COLOURED.contains(&whole.as_str())
        || !is_in(&whole) && !is_in(&format!("{before}儿")) && !matches!(kind, "a" | "j" | "nr")
}

fn write_syllable(out: &mut String, reading: &Reading, tone: u8, coloured: bool) {
    let initial = reading.initial.as_str();
    out.push_str(super::find(INITIALS, initial).unwrap_or_default());
    match (initial, reading.end.as_str()) {
        ("z" | "c" | "s", "i") => out.push('ㄭ'),
        ("zh" | "ch" | "sh" | "r", "i") => out.push('十'),
        (_, "e") if coloured => out.push('ㄦ'),
        (_, end) => out.push_str(super::find(ENDS, end).unwrap_or_default()),
    }
    if coloured && reading.end != "e" {
        out.push('R');
    }
    out.push(char::from(b'0' + tone));
}

fn is_chinese(letter: char) -> bool {
    matches!(letter, '〇' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tones(word: &str, kind: &str, first: usize, tones: &[u8]) -> Vec<u8> {
        let mut tones = tones.to_vec();
        change_tones(&word.chars().collect::<Vec<_>>(), kind, first, &mut tones);
        tones
    }

    #[test]
    fn small_words_change_with_the_next_tone() {
        assert_eq!(tones("不要", "v", 1, &[4, 4]), [2, 4]);
        assert_eq!(tones("不来", "v", 1, &[4, 2]), [4, 2]);
        assert_eq!(tones("行不行", "v", 1, &[2, 4, 2]), [2, 5, 2]);
        assert_eq!(tones("一样", "r", 2, &[1, 4]), [2, 4]);
        assert_eq!(tones("一天", "m", 2, &[1, 1]), [4, 1]);
        assert_eq!(tones("一九", "m", 1, &[1, 3]), [1, 3]);
        assert_eq!(tones("第一次", "m", 2, &[4, 1, 4]), [4, 1, 4]);
    }

    #[test]
    fn some_syllables_are_light() {
        assert_eq!(tones("我们", "r", 2, &[3, 2]), [3, 5]);
        assert_eq!(tones("妈妈", "n", 2, &[1, 1]), [1, 5]);
        assert_eq!(tones("头发", "n", 2, &[2, 4]), [2, 5]);
        assert_eq!(tones("男子", "n", 2, &[2, 3]), [2, 3]);
        assert_eq!(tones("三个", "m", 1, &[1, 4]), [1, 5]);
        assert_eq!(tones("出去", "v", 2, &[1, 4]), [1, 5]);
    }

    #[test]
    fn two_third_tones_do_not_follow_each_other() {
        assert_eq!(tones("你好", "l", 2, &[3, 3]), [2, 3]);
        assert_eq!(tones("展览馆", "n", 2, &[3, 3, 3]), [2, 2, 3]);
        assert_eq!(tones("纸老虎", "n", 1, &[3, 3, 3]), [3, 2, 3]);
    }

    /// Needs a folder with models in `LINGUA_TEST_MODELS`.
    #[test]
    fn sentences_become_sounds() {
        let Ok(models) = std::env::var("LINGUA_TEST_MODELS") else { return };
        let folder = Path::new(&models).join("paradee-zh");
        if !folder.is_dir() {
            return;
        }
        let chinese = Chinese::read(&folder).unwrap();
        for (written, spoken) in [
            ("你好！", "ㄋㄧ2ㄏㄠ3!"),
            ("我得走，你说得对。", "我3/ㄉㄟ3/ㄗㄡ3, ㄋㄧ3/ㄕ我1ㄉㄜ5ㄉ为4."),
            ("去哪儿？", "ㄑㄩ4/ㄋㄚR3?"),
            ("用iPhone 打电话", "用4 ˈIfOn ㄉㄚ3ㄉ言4ㄏ穵4"),
            ("银行很重要，不要重复。", "阴2ㄏㄤ2/ㄏㄣ3/ㄓ中4要4, ㄅㄨ2要4/ㄔ中2ㄈㄨ4."),
        ] {
            assert_eq!(chinese.of(written), spoken, "{written}");
        }
        for (written, same) in [
            ("她的頭髮很長，後來才發現。", "她的头发很长，后来才发现。"),
            ("25个", "二十五个"),
            ("2个人", "两个人"),
            ("1998年", "一九九八年"),
        ] {
            assert_eq!(chinese.of(written), chinese.of(same), "{written}");
        }
        for silent in ["", "…", "Привет"] {
            assert_eq!(chinese.of(silent), "", "{silent}");
        }
    }

    #[test]
    fn a_damaged_file_is_an_error() {
        let folder = std::env::temp_dir().join(format!("lingua-chinese-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert!(Chinese::read(&folder).is_err());
        for bytes in [&b""[..], b"PG2P", b"PG2P\x01\0\0\0\xff\xff\0\0\0\0\0\0{}", b"PG2P\x01\0\0\0\x02\0\0\0\0\0\0\0{}"]
        {
            std::fs::write(folder.join("paradee_g2p.bin"), bytes).unwrap();
            assert!(Chinese::read(&folder).is_err());
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

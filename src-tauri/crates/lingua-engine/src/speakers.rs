//! Tells speakers apart by their voice print and gives each one a voice.

use lingua_types::{Gender, LatencyMode, Settings, SpeakerProfile, Voice, VoiceRef};
use std::collections::HashMap;

// The limits were measured with the CAM++ model on recordings of many people.
// Lines of one person have a similarity of about 0.57 when they last a second and
// of 0.70 when they are longer. Two different people stay below 0.28 in 95 of 100
// cases and below 0.40 in 99.

/// Similarity from which a line belongs to a speaker who was heard lately.
const SAME_SPEAKER: f32 = 0.42;
/// The same for all others. In a film there are dozens of them, and one resembles somebody new by chance.
const RETURNING_SPEAKER: f32 = 0.50;
/// So many speakers count as heard lately. What counts is the last line that taught something about a speaker.
const LATELY: usize = 16;
/// Below [`SAME_SPEAKER`] but close enough for a short, uncertain line.
const PROBABLY_SAME: f32 = 0.30;
/// So much less alike is a line that clearly has another type of voice than the speaker.
const OTHER_TYPE: f32 = 0.2;
/// Two profiles this similar were the same person from the start.
const MERGE: f32 = 0.65;
/// A new speaker needs at least this much speech to be believed.
const NEW_SPEAKER_MS: i64 = 1_400;
/// The same for a voice that resembles somebody who was heard lately.
const NEW_SIMILAR_SPEAKER_MS: i64 = 2_500;
/// So many speakers are remembered. A film of two hours has about a hundred, with everybody who shouts once.
const MAX_SPEAKERS: usize = 200;
/// Log odds that change the type of a known voice. An ordinary line has three or four.
const CERTAIN: f32 = 3.0;
/// Log odds from which a single line says something about the type.
const CLEAR: f32 = 1.0;

struct Known {
    profile: SpeakerProfile,
    /// Average voice print, normalised.
    print: Vec<f32>,
    weight: f32,
    /// Log odds that this is the voice of a man, added up over all lines.
    man: f32,
    /// The number of the last line that taught something about this speaker.
    heard: u64,
    /// The number of the last line that this speaker got. A short one may teach nothing, but its voice is heard
    /// all the same.
    spoke: u64,
}

impl Known {
    /// How much a line sounds like this speaker. A man does not go on as a woman.
    fn resembles(&self, print: &[f32], man: Option<f32>) -> f32 {
        let differs = man.is_some_and(|man| {
            man.abs() > CLEAR && self.man.abs() > CERTAIN && man.is_sign_positive() != self.man.is_sign_positive()
        });
        similarity(&self.print, print) - if differs { OTHER_TYPE } else { 0.0 }
    }

    /// Learns from one more line, or from many, what type of voice this is.
    ///
    /// The first impression counts at once, because the first line needs a voice as well. Later the type
    /// changes only when all lines together clearly speak against it, so one shout is not enough. Then the
    /// speaker also needs another voice, unless the user has chosen it.
    fn hear(&mut self, man: f32) {
        self.man += man;
        let before = self.profile.voice_type;
        self.profile.voice_type = match before {
            Gender::Male if self.man > -CERTAIN => Gender::Male,
            Gender::Female if self.man < CERTAIN => Gender::Female,
            _ if self.man > 0.0 => Gender::Male,
            _ if self.man < 0.0 => Gender::Female,
            _ => before,
        };
        if self.profile.voice_type != before && !self.profile.voice_locked {
            self.profile.voice = None;
        }
    }
}

#[derive(Default)]
pub struct SpeakerTracker {
    known: Vec<Known>,
    session_id: String,
    /// How many lines have got a speaker.
    lines: u64,
    /// The speaker of the last one of them, as an index of `known`.
    learned: usize,
}

fn normalized(v: &[f32]) -> Vec<f32> {
    let length = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    v.iter().map(|x| x / length).collect()
}

fn similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() { -1.0 } else { a.iter().zip(b).map(|(x, y)| x * y).sum() }
}

/// Result of assigning a line.
#[derive(Debug, Clone, PartialEq)]
pub struct Assignment {
    pub speaker_id: Option<String>,
    /// True when the list of speakers changed and should be shown again.
    pub changed: bool,
}

impl SpeakerTracker {
    pub fn new(session_id: impl Into<String>) -> Self {
        Self { session_id: session_id.into(), ..Self::default() }
    }

    /// Finds the speaker of a line. `print` is the voice print, and `man` are the log odds that a man speaks.
    pub fn assign(
        &mut self,
        print: &[f32],
        man: Option<f32>,
        duration_ms: i64,
        new_id: impl FnOnce() -> String,
    ) -> Assignment {
        let print = normalized(print);
        let lately = self.lately();
        let best = self
            .known
            .iter()
            .enumerate()
            .map(|(i, k)| (i, k.resembles(&print, man), k.heard >= lately))
            .filter(|(_, score, lately)| *score >= if *lately { PROBABLY_SAME } else { RETURNING_SPEAKER })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let enough = if best.is_some() { NEW_SIMILAR_SPEAKER_MS } else { NEW_SPEAKER_MS };
        let index = match best {
            Some((i, score, _)) if score >= SAME_SPEAKER => i,
            _ if duration_ms >= enough && self.make_room() => {
                self.insert(new_id(), print.clone());
                self.known.len() - 1
            }
            // Too short to learn from, so only the name is taken.
            Some((i, ..)) => {
                self.lines += 1;
                self.known[i].spoke = self.lines;
                return Assignment { speaker_id: Some(self.known[i].profile.id.clone()), changed: false };
            }
            None => return Assignment { speaker_id: None, changed: false },
        };

        self.lines += 1;
        self.learned = index;
        let known = &mut self.known[index];
        (known.heard, known.spoke) = (self.lines, self.lines);
        let fresh = known.weight == 0.0;
        // Long lines describe a voice better, but no single line may dominate.
        let weight = (duration_ms as f32 / 1000.0).clamp(0.3, 6.0);
        let old = known.weight.min(60.0);
        let mixed: Vec<f32> = known.print.iter().zip(&print).map(|(a, b)| a * old + b * weight).collect();
        known.print = normalized(&mixed);
        known.weight += weight;
        known.profile.speech_ms += duration_ms;
        let before = known.profile.voice_type;
        if let Some(man) = man {
            known.hear(man);
        }
        let id = known.profile.id.clone();
        let changed = fresh || before != known.profile.voice_type;
        Assignment { speaker_id: Some(id), changed }
    }

    /// The first of the lines that count as heard lately: the latest [`LATELY`] speakers have one of them.
    /// Somebody whom the user added by hand has no voice print and takes none of these places.
    fn lately(&self) -> u64 {
        let mut heard: Vec<_> = self.known.iter().filter(|k| !k.print.is_empty()).map(|k| k.heard).collect();
        heard.sort_unstable_by(|a, b| b.cmp(a));
        heard.get(LATELY - 1).copied().unwrap_or(0)
    }

    /// Makes sure that one more speaker can be remembered. In a very long session, whoever has been silent for longest
    /// is forgotten for it, but nobody whom the user has named or given a voice. The history keeps them all.
    /// Returns false when nobody can be forgotten.
    fn make_room(&mut self) -> bool {
        if self.known.len() < MAX_SPEAKERS {
            return true;
        }
        let is_free = |k: &Known| k.profile.name.is_none() && !k.profile.voice_locked;
        let silent = (0..self.known.len()).filter(|&i| is_free(&self.known[i])).min_by_key(|&i| self.known[i].heard);
        silent.map(|i| self.known.remove(i)).is_some()
    }

    fn insert(&mut self, id: String, print: Vec<f32>) -> &mut SpeakerProfile {
        let profile = SpeakerProfile {
            id,
            session_id: self.session_id.clone(),
            number: self.known.iter().map(|k| k.profile.number).max().unwrap_or(0) + 1,
            name: None,
            voice_type: Gender::Unknown,
            voice: None,
            voice_locked: false,
            speech_ms: 0,
        };
        self.known.push(Known { profile, print, weight: 0.0, man: 0.0, heard: self.lines, spoke: self.lines });
        &mut self.known.last_mut().expect("just added").profile
    }

    /// A speaker the user named by hand. It has no voice print, so only the user assigns lines to it.
    pub fn add(&mut self, id: String, name: String) -> SpeakerProfile {
        let profile = self.insert(id, vec![]);
        profile.name = Some(name);
        profile.clone()
    }

    /// Joins the speaker of the last line with another one when both turned out to be one person.
    /// Returns `(old id, kept id)`.
    pub fn merge_similar(&mut self) -> Option<(String, String)> {
        let print = &self.known.get(self.learned)?.print;
        let others = self.known.iter().enumerate().filter(|(i, _)| *i != self.learned);
        let (twin, _) = others
            .map(|(i, k)| (i, similarity(&k.print, print)))
            .filter(|(_, score)| *score >= MERGE)
            .max_by(|a, b| a.1.total_cmp(&b.1))?;
        let gone = self.known.remove(self.learned.max(twin));
        self.learned = self.learned.min(twin);
        let kept = &mut self.known[self.learned];
        let mixed: Vec<f32> =
            kept.print.iter().zip(&gone.print).map(|(x, y)| x * kept.weight + y * gone.weight).collect();
        kept.print = normalized(&mixed);
        kept.weight += gone.weight;
        kept.heard = kept.heard.max(gone.heard);
        kept.spoke = kept.spoke.max(gone.spoke);
        kept.profile.speech_ms += gone.profile.speech_ms;
        kept.profile.name = kept.profile.name.take().or(gone.profile.name);
        if !kept.profile.voice_locked && gone.profile.voice_locked {
            (kept.profile.voice, kept.profile.voice_locked) = (gone.profile.voice, true);
        }
        kept.hear(gone.man);
        Some((gone.profile.id, kept.profile.id.clone()))
    }

    pub fn profiles(&self) -> Vec<SpeakerProfile> {
        self.known.iter().map(|k| k.profile.clone()).collect()
    }

    pub fn get(&self, id: &str) -> Option<&SpeakerProfile> {
        self.known.iter().find(|k| k.profile.id == id).map(|k| &k.profile)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut SpeakerProfile> {
        self.known.iter_mut().find(|k| k.profile.id == id).map(|k| &mut k.profile)
    }

    /// Gives every speaker without a voice one of their own. Returns true when something changed.
    pub fn cast(&mut self, voices: &[Voice], language: &str, preferred: Option<&VoiceRef>, mode: LatencyMode) -> bool {
        let usable = usable(voices, language);
        for profile in self.known.iter_mut().map(|k| &mut k.profile).filter(|p| !p.voice_locked) {
            // A voice that no longer exists or speaks another language is replaced.
            profile.voice.take_if(|v| !usable.iter().any(|u| u.reference() == *v));
        }
        let mut heard = self.voices_heard();
        let mut open: Vec<_> = self.known.iter_mut().filter(|k| k.profile.voice.is_none()).collect();
        // Whoever spoke last chooses last, so the people who talk with each other get different voices.
        open.sort_by_key(|k| k.spoke);
        for k in &mut open {
            k.profile.voice = pick_voice(&usable, k.profile.voice_type, preferred, &heard, mode);
            note(&mut heard, k);
        }
        !open.is_empty()
    }

    /// When each voice was heard last.
    fn voices_heard(&self) -> HashMap<VoiceRef, u64> {
        let mut heard = HashMap::new();
        self.known.iter().for_each(|k| note(&mut heard, k));
        heard
    }

    /// The voices that the next man and the next woman would get.
    pub fn next_voices(
        &self,
        voices: &[Voice],
        language: &str,
        preferred: Option<&VoiceRef>,
        mode: LatencyMode,
    ) -> Vec<VoiceRef> {
        let usable = usable(voices, language);
        let heard = self.voices_heard();
        let next = |wanted| pick_voice(&usable, wanted, preferred, &heard, mode);
        [Gender::Male, Gender::Female].into_iter().filter_map(next).collect()
    }

    /// Starts over with voices, for example after the target language changed.
    pub fn uncast(&mut self) {
        for k in self.known.iter_mut().filter(|k| !k.profile.voice_locked) {
            k.profile.voice = None;
        }
    }
}

/// Remembers when the voice of a speaker was heard last. Zero is left for a voice that nobody has.
fn note(heard: &mut HashMap<VoiceRef, u64>, speaker: &Known) {
    if let Some(voice) = &speaker.profile.voice {
        let last = heard.entry(voice.clone()).or_default();
        *last = (*last).max(speaker.spoke + 1);
    }
}

fn usable<'a>(voices: &'a [Voice], language: &str) -> Vec<&'a Voice> {
    voices.iter().filter(|v| v.installed && v.speaks(language)).collect()
}

/// The voices that a session needs from its beginning on: the one for everybody and, when it tells speakers apart,
/// those that the first man and the first woman get.
pub fn first_voices(voices: &[Voice], settings: &Settings, tells_apart: bool) -> Vec<VoiceRef> {
    let (language, mode) = (&settings.translation.target_language, settings.recognition.latency_mode);
    let preferred = settings.dubbing.voices.get(language);
    let mut first: Vec<_> =
        pick_voice(&usable(voices, language), Gender::Unknown, preferred, &HashMap::new(), mode).into_iter().collect();
    if tells_apart && settings.dubbing.auto_assign {
        first.extend(SpeakerTracker::default().next_voices(voices, language, preferred, mode));
    }
    first
}

/// The best voice for somebody new: right voice type first, then one that nobody has or that was silent for longest,
/// then the user's favourites. After that the voices come first that speak nearly at once, as long as the user does
/// not want accuracy above all.
pub fn pick_voice(
    voices: &[&Voice],
    wanted: Gender,
    preferred: Option<&VoiceRef>,
    heard: &HashMap<VoiceRef, u64>,
    mode: LatencyMode,
) -> Option<VoiceRef> {
    voices
        .iter()
        .enumerate()
        .min_by_key(|(order, v)| {
            let reference = v.reference();
            let mismatch = match (wanted, v.gender) {
                (Gender::Unknown, _) => 0,
                (a, b) if a == b => 0,
                (_, Gender::Unknown | Gender::Neutral) => 1,
                _ => 2,
            };
            let last = heard.get(&reference).copied().unwrap_or(0);
            let is_slow = mode.prefers_fast_voices() && !v.is_fast();
            (mismatch, last, preferred != Some(&reference), !v.favorite, is_slow, *order)
        })
        .map(|(_, v)| v.reference())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn print(direction: usize, noise: f32) -> Vec<f32> {
        (0..8).map(|i| if i == direction { 1.0 } else { noise * ((i * 7 + direction) % 3) as f32 }).collect()
    }

    // What an ordinary line of a man and of a woman says.
    const MAN: f32 = 4.0;
    const WOMAN: f32 = -4.0;

    fn assign(t: &mut SpeakerTracker, p: &[f32], man: f32, ms: i64) -> Assignment {
        let n = t.known.len() + 1;
        t.assign(p, Some(man), ms, || format!("s{n}"))
    }

    fn voice(id: &str, gender: Gender, language: &str) -> Voice {
        Voice {
            connection_id: "local".into(),
            voice_id: id.into(),
            name: id.into(),
            provider_name: "Local".into(),
            languages: vec![language.into()],
            accent: None,
            gender,
            age: None,
            description: None,
            tags: vec![],
            styles: vec![],
            installed: true,
            model_id: None,
            license: None,
            favorite: false,
        }
    }

    #[test]
    fn recognises_returning_speakers() {
        let mut t = SpeakerTracker::new("x");
        assert_eq!(assign(&mut t, &print(0, 0.0), MAN, 3000).speaker_id.as_deref(), Some("s1"));
        assert_eq!(assign(&mut t, &print(1, 0.0), WOMAN, 3000).speaker_id.as_deref(), Some("s2"));
        let again = assign(&mut t, &print(0, 0.1), MAN, 2000);
        assert_eq!((again.speaker_id.as_deref(), again.changed), (Some("s1"), false));
        assert_eq!(t.get("s1").unwrap().voice_type, Gender::Male);
        assert_eq!(t.get("s2").unwrap().voice_type, Gender::Female);
        assert_eq!(t.get("s1").unwrap().speech_ms, 5000);
    }

    #[test]
    fn a_voice_between_two_people_needs_a_long_line_to_become_a_third() {
        // Similarity to the first speaker is 0.35.
        let near: Vec<f32> = (0..8).map(|i| [0.35, 0.936].get(i).copied().unwrap_or(0.0)).collect();
        let mut t = SpeakerTracker::new("x");
        assign(&mut t, &print(0, 0.0), MAN, 3000);
        assert_eq!(assign(&mut t, &near, MAN, 2000).speaker_id.as_deref(), Some("s1"));
        assert_eq!(t.get("s1").unwrap().speech_ms, 3000, "an uncertain line must not blur the voice print");
        assert_eq!(assign(&mut t, &near, MAN, 2600).speaker_id.as_deref(), Some("s2"));
    }

    /// The voice of one of many people, with some of the voice of another one in it.
    fn person(who: usize, likeness: f32, other: usize) -> Vec<f32> {
        let mut print = vec![0.0; 2 * MAX_SPEAKERS];
        print[who] = (1.0 - likeness * likeness).sqrt();
        print[other] += likeness;
        print
    }

    #[test]
    fn a_film_has_more_people_than_can_talk_with_each_other() {
        let mut t = SpeakerTracker::new("x");
        for who in 0..60 {
            let id = assign(&mut t, &person(who, 0.0, 0), MAN, 2000).speaker_id;
            assert_eq!(id, Some(format!("s{}", who + 1)));
        }
        assert_eq!(assign(&mut t, &person(0, 0.0, 0), MAN, 2000).speaker_id.as_deref(), Some("s1"), "is back");
        assert_eq!(t.profiles().len(), 60);
    }

    #[test]
    fn somebody_who_was_silent_for_long_must_sound_more_alike() {
        let after = |others: usize, likeness: f32, ms: i64| {
            let mut t = SpeakerTracker::new("x");
            assign(&mut t, &person(0, 0.0, 0), MAN, 3000);
            (0..others).for_each(|who| drop(assign(&mut t, &person(100 + who, 0.0, 0), MAN, 3000)));
            assign(&mut t, &person(1, likeness, 0), MAN, ms).speaker_id
        };
        assert_eq!(after(15, 0.45, 3000).as_deref(), Some("s1"));
        assert_eq!(after(16, 0.45, 3000).as_deref(), Some("s18"), "somebody new");
        assert_eq!(after(16, 0.55, 3000).as_deref(), Some("s1"));
        // A line that is too short for somebody new can only belong to somebody who was heard lately.
        assert_eq!(after(15, 0.35, 1000).as_deref(), Some("s1"));
        assert_eq!(after(16, 0.35, 1000), None);
        // Only somebody who was heard lately makes a new voice wait for a longer line.
        assert_eq!(after(15, 0.35, 2000).as_deref(), Some("s1"));
        assert_eq!(after(16, 0.45, 2000).as_deref(), Some("s18"));
    }

    #[test]
    fn a_line_that_teaches_nothing_keeps_nobody_among_those_heard_lately() {
        let mut t = SpeakerTracker::new("x");
        (0..16).for_each(|who| drop(assign(&mut t, &person(who, 0.0, 0), MAN, 3000)));
        // A short line takes the name of the first speaker, and then somebody new speaks.
        assert_eq!(assign(&mut t, &person(20, 0.35, 0), MAN, 1000).speaker_id.as_deref(), Some("s1"));
        assert_eq!(assign(&mut t, &person(21, 0.0, 0), MAN, 3000).speaker_id.as_deref(), Some("s17"));
        // Sixteen others have taught something since the first one did, so that one must sound more alike again.
        assert_eq!(assign(&mut t, &person(22, 0.45, 0), MAN, 3000).speaker_id.as_deref(), Some("s18"));
    }

    #[test]
    fn a_speaker_added_by_hand_is_not_among_those_heard_lately() {
        let mut t = SpeakerTracker::new("x");
        (0..16).for_each(|who| drop(assign(&mut t, &person(who, 0.0, 0), MAN, 3000)));
        t.add("hand".into(), "Anna".into());
        // Only fifteen others were heard after the first speaker, who therefore needs no more than the usual likeness.
        assert_eq!(assign(&mut t, &person(20, 0.45, 0), MAN, 3000).speaker_id.as_deref(), Some("s1"));
    }

    #[test]
    fn a_man_does_not_go_on_as_a_woman() {
        let mut t = SpeakerTracker::new("x");
        assign(&mut t, &person(0, 0.0, 0), MAN, 3000);
        assert_eq!(assign(&mut t, &person(1, 0.55, 0), 0.0, 1000).speaker_id.as_deref(), Some("s1"));
        // A line of a woman that is too short for somebody new still takes his name.
        assert_eq!(assign(&mut t, &person(2, 0.55, 0), WOMAN, 2000).speaker_id.as_deref(), Some("s1"));
        assert_eq!(assign(&mut t, &person(2, 0.55, 0), WOMAN, 3000).speaker_id.as_deref(), Some("s2"));
        assert_eq!(assign(&mut t, &person(3, 0.8, 0), WOMAN, 3000).speaker_id.as_deref(), Some("s1"), "he shouts");
        // Without the sound model only the voice print counts.
        let unknown = t.assign(&person(4, 0.55, 0), None, 3000, || "new".into());
        assert_eq!(unknown.speaker_id.as_deref(), Some("s1"));
    }

    #[test]
    fn the_type_of_a_voice_counts_only_when_line_and_speaker_are_clear() {
        // A line that says little about its type goes on with a man.
        let mut t = SpeakerTracker::new("x");
        assign(&mut t, &person(0, 0.0, 0), MAN, 3000);
        assert_eq!(assign(&mut t, &person(1, 0.55, 0), -0.5, 3000).speaker_id.as_deref(), Some("s1"));
        // A clear line goes on with somebody whose type is not certain yet.
        let mut t = SpeakerTracker::new("x");
        assign(&mut t, &person(0, 0.0, 0), 2.0, 3000);
        assert_eq!(assign(&mut t, &person(1, 0.55, 0), WOMAN, 3000).speaker_id.as_deref(), Some("s1"));
    }

    #[test]
    fn a_session_of_days_forgets_whoever_was_silent_for_longest() {
        let mut t = SpeakerTracker::new("x");
        (0..MAX_SPEAKERS).for_each(|who| drop(assign(&mut t, &person(who, 0.0, 0), MAN, 3000)));
        t.get_mut("s1").unwrap().name = Some("Anna".into());
        t.get_mut("s2").unwrap().voice_locked = true;
        assign(&mut t, &person(2, 0.0, 0), MAN, 3000);
        let fresh = t.assign(&person(MAX_SPEAKERS, 0.0, 0), Some(MAN), 3000, || "new".into());
        assert_eq!((fresh.speaker_id.as_deref(), t.profiles().len()), (Some("new"), MAX_SPEAKERS));
        assert_eq!(t.get("new").unwrap().number, MAX_SPEAKERS as u32 + 1);
        assert!(t.get("s4").is_none());
        assert!(["s1", "s2", "s3", "s5"].iter().all(|id| t.get(id).is_some()));
    }

    #[test]
    fn a_speaker_added_by_hand_is_never_assigned_automatically() {
        let mut t = SpeakerTracker::new("x");
        assert_eq!(t.add("hand".into(), "Anna".into()).number, 1);
        assert_eq!(assign(&mut t, &print(0, 0.0), MAN, 3000).speaker_id.as_deref(), Some("s2"));
        assert_eq!(t.merge_similar(), None);
        assert_eq!(t.profiles().len(), 2);
    }

    #[test]
    fn a_short_unknown_voice_creates_no_speaker() {
        let mut t = SpeakerTracker::new("x");
        assign(&mut t, &print(0, 0.0), MAN, 3000);
        assert_eq!(assign(&mut t, &print(3, 0.0), WOMAN, 600).speaker_id, None);
        assert_eq!(t.profiles().len(), 1);
    }

    #[test]
    fn profiles_of_one_person_are_joined_and_a_chosen_voice_survives() {
        let mut t = SpeakerTracker::new("x");
        assign(&mut t, &print(0, 0.0), MAN, 3000);
        assign(&mut t, &print(1, 0.0), MAN, 3000);
        assert_eq!(t.merge_similar(), None);
        t.known[1].print = normalized(&print(0, 0.05));
        t.known[1].profile.voice = Some(voice("m1", Gender::Male, "vi").reference());
        t.known[1].profile.voice_locked = true;
        assert_eq!(t.merge_similar(), Some(("s2".into(), "s1".into())));
        assert_eq!(t.get("s1").unwrap().voice.as_ref().unwrap().voice_id, "m1");
    }

    #[test]
    fn every_speaker_gets_a_fitting_voice_of_their_own() {
        let mut t = SpeakerTracker::new("x");
        assign(&mut t, &print(0, 0.0), MAN, 3000);
        assign(&mut t, &print(1, 0.0), WOMAN, 3000);
        assign(&mut t, &print(2, 0.0), MAN, 3000);
        let voices = [
            voice("f1", Gender::Female, "vi"),
            voice("m1", Gender::Male, "vi"),
            voice("m2", Gender::Male, "vi"),
            voice("en", Gender::Male, "en"),
        ];
        assert!(t.cast(&voices, "vi", None, LatencyMode::Balanced));
        let ids: Vec<_> = t.profiles().into_iter().map(|p| p.voice.unwrap().voice_id).collect();
        assert_eq!(ids, ["m1", "f1", "m2"]);
        assert!(!t.cast(&voices, "vi", None, LatencyMode::Balanced), "nothing left to assign");
        // After a change of language the voices no longer fit.
        assert!(t.cast(&voices, "en", None, LatencyMode::Balanced));
        assert_eq!(t.get("s1").unwrap().voice.as_ref().unwrap().voice_id, "en");
    }

    #[test]
    fn when_the_voices_run_out_the_one_that_was_silent_for_longest_is_shared() {
        let voices = [voice("m1", Gender::Male, "vi"), voice("m2", Gender::Male, "vi")];
        let mut t = SpeakerTracker::new("x");
        let mut say = |who: usize| {
            let id = assign(&mut t, &person(who, 0.0, 0), MAN, 3000).speaker_id.unwrap();
            t.cast(&voices, "vi", None, LatencyMode::Balanced);
            t.get(&id).unwrap().voice.clone().unwrap().voice_id
        };
        assert_eq!([0, 1, 0, 2, 0, 1, 3].map(&mut say), ["m1", "m2", "m1", "m2", "m1", "m2", "m1"]);
    }

    #[test]
    fn a_joined_speaker_has_spoken_when_either_of_the_two_did() {
        let voices = [voice("m1", Gender::Male, "vi"), voice("m2", Gender::Male, "vi")];
        let mut t = SpeakerTracker::new("x");
        let say = |t: &mut SpeakerTracker, who: usize| {
            let id = assign(t, &person(who, 0.0, 0), MAN, 3000).speaker_id.unwrap();
            t.cast(&voices, "vi", None, LatencyMode::Balanced);
            t.get(&id).unwrap().voice.clone().unwrap().voice_id
        };
        assert_eq!([0, 1, 2].map(|who| say(&mut t, who)), ["m1", "m2", "m1"]);
        // The third speaker turns out to be the first one, who has therefore spoken last.
        t.known[2].print = t.known[0].print.clone();
        assert_eq!(t.merge_similar(), Some(("s3".into(), "s1".into())));
        assert_eq!((t.known[0].heard, t.known[0].spoke), (3, 3));
        assert_eq!(say(&mut t, 3), "m2");
    }

    #[test]
    fn a_voice_is_heard_with_a_line_that_teaches_nothing_as_well() {
        let voices = [voice("m1", Gender::Male, "vi"), voice("m2", Gender::Male, "vi")];
        let mut t = SpeakerTracker::new("x");
        let mut say = |print: Vec<f32>, ms: i64| {
            let id = assign(&mut t, &print, MAN, ms).speaker_id.unwrap();
            t.cast(&voices, "vi", None, LatencyMode::Balanced);
            let voice = t.get(&id).unwrap().voice.clone().unwrap().voice_id;
            (id, voice)
        };
        assert_eq!(say(person(0, 0.0, 0), 3000), ("s1".into(), "m1".into()));
        assert_eq!(say(person(1, 0.0, 0), 3000), ("s2".into(), "m2".into()));
        // A short line that sounds a little like the first speaker takes the name alone.
        assert_eq!(say(person(2, 0.35, 0), 1000), ("s1".into(), "m1".into()));
        assert_eq!(say(person(3, 0.0, 0), 3000), ("s3".into(), "m2".into()), "the first voice was heard a moment ago");
    }

    #[test]
    fn after_a_change_of_language_the_last_speakers_have_different_voices() {
        let mut t = SpeakerTracker::new("x");
        [0, 1, 2, 3, 0].into_iter().for_each(|who| drop(assign(&mut t, &person(who, 0.0, 0), MAN, 3000)));
        let voices = [voice("m1", Gender::Male, "vi"), voice("m2", Gender::Male, "vi")];
        t.cast(&voices, "vi", None, LatencyMode::Balanced);
        let ids: Vec<_> = t.profiles().into_iter().map(|p| p.voice.unwrap().voice_id).collect();
        assert_eq!(ids, ["m2", "m1", "m2", "m1"], "the first one spoke last, after the fourth one");
    }

    #[test]
    fn the_type_of_a_voice_changes_only_when_all_lines_speak_against_it() {
        let voices = [voice("f1", Gender::Female, "vi"), voice("m1", Gender::Male, "vi")];
        let mut t = SpeakerTracker::new("x");
        let mut say = |man: f32| {
            let changed = assign(&mut t, &print(0, 0.0), man, 3000).changed;
            assert_eq!(t.cast(&voices, "vi", None, LatencyMode::Balanced), changed);
            t.profiles()[0].voice.clone().unwrap().voice_id
        };
        assert_eq!(say(2.0), "m1");
        assert_eq!(say(-4.5), "m1", "he shouts once");
        assert_eq!(say(-1.0), "f1", "all lines together sound like a woman");
        assert_eq!(say(4.0), "f1");
        assert_eq!(say(-0.5), "f1");
    }

    #[test]
    fn a_voice_that_the_user_has_chosen_stays() {
        let mut t = SpeakerTracker::new("x");
        assign(&mut t, &print(0, 0.0), WOMAN, 3000);
        let chosen = voice("f1", Gender::Female, "vi").reference();
        let profile = t.get_mut("s1").unwrap();
        (profile.voice, profile.voice_locked) = (Some(chosen.clone()), true);
        assert!(assign(&mut t, &print(0, 0.0), 3.0 * MAN, 3000).changed);
        assert_eq!((t.get("s1").unwrap().voice_type, &t.get("s1").unwrap().voice), (Gender::Male, &Some(chosen)));
    }

    #[test]
    fn a_voice_that_speaks_at_once_comes_first_unless_accuracy_counts_most() {
        let mut quick = voice("quick", Gender::Female, "vi");
        quick.tags = vec!["calm".into(), Voice::FAST.into()];
        let mut liked = voice("liked", Gender::Female, "vi");
        let mut choose = |wanted, mode, favorite| {
            liked.favorite = favorite;
            let voices = [&voice("man", Gender::Male, "vi"), &voice("woman", Gender::Female, "vi"), &quick, &liked];
            pick_voice(&voices, wanted, None, &HashMap::new(), mode).unwrap().voice_id
        };
        assert_eq!(choose(Gender::Unknown, LatencyMode::LowLatency, false), "quick");
        assert_eq!(choose(Gender::Unknown, LatencyMode::Balanced, false), "quick");
        assert_eq!(choose(Gender::Unknown, LatencyMode::Accuracy, false), "man");
        // The voice of a woman does not fit a man, and the user knows best.
        assert_eq!(choose(Gender::Male, LatencyMode::Balanced, false), "man");
        assert_eq!(choose(Gender::Female, LatencyMode::Balanced, true), "liked");
    }

    #[test]
    fn few_voices_are_shared_and_none_is_no_error() {
        let mut t = SpeakerTracker::new("x");
        assign(&mut t, &print(0, 0.0), MAN, 3000);
        assign(&mut t, &print(1, 0.0), WOMAN, 3000);
        t.cast(&[voice("only", Gender::Female, "vi")], "vi", None, LatencyMode::Balanced);
        assert!(t.profiles().iter().all(|p| p.voice.as_ref().unwrap().voice_id == "only"));
        t.uncast();
        t.cast(&[], "vi", None, LatencyMode::Balanced);
        assert!(t.profiles().iter().all(|p| p.voice.is_none()));
    }

    #[test]
    fn a_voice_that_is_not_downloaded_is_never_picked() {
        let mut t = SpeakerTracker::new("x");
        assign(&mut t, &print(0, 0.0), MAN, 3000);
        let mut v = voice("m1", Gender::Male, "vi");
        v.installed = false;
        t.cast(&[v], "vi", None, LatencyMode::Balanced);
        assert!(t.profiles()[0].voice.is_none());
    }
}

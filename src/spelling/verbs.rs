//! English verbs that change in the middle: a search for "bought" looks for "buy" too. The word
//! index knows the endings that all verbs share. Verbs with a form that means something else in
//! notes ("left", "found", "wound", "saw", "meant") are left out.

const VERBS: &str = "arise arose arisen
become became
begin began begun
bend bent
bind bound
bleed bled
blow blew blown
break broke broken
breed bred
bring brought
build built
buy bought
catch caught
choose chose chosen
creep crept
deal dealt
dig dug
draw drew drawn
drink drank drunk
drive drove driven
eat ate eaten
fall fell fallen
feed fed
fight fought
flee fled
fly flew flown
forget forgot forgotten
freeze froze frozen
give gave given
grow grew grown
hang hung
hide hid hidden
hold held
keep kept
know knew known
lead led
lend lent
lose lost
make made
meet met
overcome overcame
overthrow overthrew overthrown
pay paid
rise rose risen
run ran
say said
seek sought
sell sold
send sent
shake shook shaken
shoot shot
shrink shrank shrunk
sing sang sung
sink sank sunk
sleep slept
slide slid
speak spoke spoken
spend spent
spin spun
stand stood
steal stole stolen
stick stuck
strike struck
swear swore sworn
sweep swept
swim swam swum
swing swung
take took taken
teach taught
tear tore torn
tell told
think thought
throw threw thrown
undergo underwent undergone
understand understood
wear wore worn
win won
withdraw withdrew withdrawn
write wrote written";

/// The other forms of the verb this lowercase word is a form of.
pub fn forms(word: &str) -> impl Iterator<Item = &'static str> {
    let verb = VERBS.lines().find(|verb| {
        let mut forms = verb.split(' ');
        let base = forms.next().expect("every line has a word");
        word == base || forms.any(|form| form == word) || has_ending(word, base)
    });
    let own = word.to_string();
    verb.into_iter()
        .flat_map(|verb| verb.split(' '))
        .filter(move |form| *form != own)
}

/// "Teaches" and "teaching" of "teach", "driving" of "drive", "winning" of "win".
fn has_ending(word: &str, base: &str) -> bool {
    let short = base.strip_suffix('e').unwrap_or(base);
    let Some(ending) = word.strip_prefix(short) else {
        return false;
    };
    let last = &base[base.len() - 1..];
    // "Wines" is no form of "win".
    let is_plural = ending == "es" && (last == "e" || last == "h") || ending == "s";
    is_plural || ending == "ing" || ending.strip_prefix(last) == Some("ing")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_forms_of_a_verb() {
        for (word, others) in [
            ("bought", "buy"),
            ("teaching", "teach taught"),
            ("teaches", "teach taught"),
            ("rose", "rise risen"),
            ("driving", "drive drove driven"),
            ("winning", "win won"),
            ("thinks", "think thought"),
            ("wines", ""),
            ("wing", ""),
            ("osmosis", ""),
        ] {
            assert_eq!(forms(word).collect::<Vec<_>>().join(" "), others, "{word}");
        }
    }
}

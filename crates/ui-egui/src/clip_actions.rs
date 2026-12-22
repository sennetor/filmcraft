//! Clip actions: buttons an automation client adds to the Properties panel for particular clips.
//!
//! A host that embeds the editor can do things to a clip that the editor itself cannot, such as
//! drawing a generated picture again. `ui.set {"clipActions": [{"id", "label", "clips"}]}` offers
//! such an action: the Properties panel shows a button with that label while one of those clips is
//! the selected one. A click is not carried out here; it is reported in `ui.inspect` as
//! `clipActionClicked: {"id", "clip", "seq"}`, where `seq` goes up by one with every click, and the
//! client does the work through the usual commands. `ui.set {"clipActions": null}` removes the
//! buttons. The label is the client's own text, already in the viewer's language; it is not looked
//! up in the catalogs.

/// The most actions a client may offer at once: the panel is an inspector, not a toolbar.
const MAX_ACTIONS: usize = 8;
const MAX_ID: usize = 64;
const MAX_LABEL: usize = 80;

/// One offered action, as set by `ui.set {"clipActions": …}` and read back in `ui.inspect`.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClipAction {
    /// The client's name for the action (`regenerate`): letters, digits, `.`, `_` and `-`.
    pub id: String,
    /// The button's text ("Draw shot 3 again").
    pub label: String,
    /// The clips the button is shown for.
    pub clips: Vec<u64>,
}

/// The last click on an action button, as `ui.inspect` reports it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Click {
    pub id: String,
    pub clip: u64,
    /// Counts clicks since the app started, so a client can tell a new click from one it has seen.
    pub seq: u64,
}

/// The actions on offer and the last click.
#[derive(Debug, Default)]
pub struct State {
    actions: Vec<ClipAction>,
    clicked: Option<Click>,
}

impl State {
    /// Replace the offered actions. Refuses a list the panel could not show sensibly.
    pub fn set(&mut self, actions: Vec<ClipAction>) -> Result<(), String> {
        if actions.len() > MAX_ACTIONS {
            return Err(format!("at most {MAX_ACTIONS} clip actions"));
        }
        for a in &actions {
            let id_ok = !a.id.is_empty() && a.id.len() <= MAX_ID && a.id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
            if !id_ok {
                return Err(format!("clip action id `{}` must be 1 to {MAX_ID} letters, digits, `.`, `_` or `-`", a.id));
            }
            if a.label.trim().is_empty() || a.label.chars().count() > MAX_LABEL {
                return Err(format!("clip action `{}` needs a label of 1 to {MAX_LABEL} characters", a.id));
            }
        }
        self.actions = actions;
        Ok(())
    }

    pub fn actions(&self) -> &[ClipAction] {
        &self.actions
    }

    /// The actions offered for `clip`, in the order the client gave them.
    pub fn for_clip(&self, clip: u64) -> impl Iterator<Item = &ClipAction> {
        self.actions.iter().filter(move |a| a.clips.contains(&clip))
    }

    /// Record a click on action `id` for `clip`.
    pub fn click(&mut self, id: &str, clip: u64) {
        let seq = self.clicked.as_ref().map_or(0, |c| c.seq).saturating_add(1);
        self.clicked = Some(Click { id: id.to_owned(), clip, seq });
    }

    pub fn clicked(&self) -> Option<&Click> {
        self.clicked.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(id: &str, label: &str, clips: &[u64]) -> ClipAction {
        ClipAction { id: id.into(), label: label.into(), clips: clips.to_vec() }
    }

    #[test]
    fn an_action_is_offered_only_for_its_clips() {
        let mut s = State::default();
        s.set(vec![action("regenerate", "Draw it again", &[4, 9]), action("film", "Film it", &[9])]).unwrap();
        assert_eq!(s.for_clip(4).map(|a| a.id.as_str()).collect::<Vec<_>>(), ["regenerate"]);
        assert_eq!(s.for_clip(9).count(), 2);
        assert_eq!(s.for_clip(5).count(), 0);
    }

    #[test]
    fn each_click_is_told_apart_from_the_one_before() {
        let mut s = State::default();
        s.click("regenerate", 4);
        let first = s.clicked().cloned().unwrap();
        s.click("regenerate", 4);
        let second = s.clicked().cloned().unwrap();
        assert_eq!((second.id.as_str(), second.clip), ("regenerate", 4));
        assert!(second.seq > first.seq);
    }

    #[test]
    fn a_list_the_panel_cannot_show_is_refused_and_changes_nothing() {
        let mut s = State::default();
        s.set(vec![action("regenerate", "Draw it again", &[4])]).unwrap();
        assert!(s.set(vec![action("has space", "x", &[1])]).is_err());
        assert!(s.set(vec![action("ok", "  ", &[1])]).is_err());
        assert!(s.set((0..=MAX_ACTIONS as u64).map(|i| action("a", "b", &[i])).collect()).is_err());
        assert_eq!(s.actions().len(), 1);
    }
}

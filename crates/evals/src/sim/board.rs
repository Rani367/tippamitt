//! What Tip draws over the screen. The pretend Mac keeps all of it, so that a task can say what should have been marked.

use super::{
    Sim,
    bridge::{Inner, Owner, lock},
    ui::Area,
};
use contract::{Anchor, Direction, Draw, Mark, Rect, Ref, Shape, Sight};

/// One mark, in the words of the thing it belongs to and not in those of the planner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub shape: Shape,
    /// What the app calls the thing. Empty for a menu, a key, or words without a control.
    pub key: String,
    /// What it is called on screen, or the way through the menus.
    pub name: String,
    pub note: String,
    pub number: Option<u32>,
    /// A step of a lesson.
    pub is_step: bool,
}

/// Where the pretend menus are. They are never open, so there is only the title in the menu bar.
const MENU_BAR: Rect = Rect {
    x: 60.0,
    y: 0.0,
    w: 400.0,
    h: 24.0,
};

impl Inner {
    /// Key and name of an element, the name as a person would read it.
    fn called(&self, r: Ref) -> (String, String) {
        let Ok((v, at, owner)) = self.find_live(r) else {
            return Default::default();
        };
        if let Owner::Spot { name, .. } = owner {
            return (String::new(), name);
        }
        let Some(n) = at.map(|i| &v.nodes[i]) else {
            return Default::default();
        };
        let name = if n.name.is_empty() {
            n.value.clone().unwrap_or_default()
        } else {
            n.name.clone()
        };
        (n.key.clone(), name)
    }

    fn sight(&self, r: Ref) -> Sight {
        let Ok((v, at, owner)) = self.find_live(r) else {
            return Sight::Gone;
        };
        let front = self.mac.front_view();
        if front.is_none_or(|f| (f.app, f.win.key) != (v.app, v.win.key.clone())) {
            return Sight::Hidden;
        }
        let Some(n) = at.map(|i| &v.nodes[i]) else {
            let Owner::Spot { at, .. } = owner else {
                return Sight::Gone;
            };
            return Sight::At(Rect {
                x: at.x - 10.0,
                y: at.y - 10.0,
                w: 20.0,
                h: 20.0,
            });
        };
        if n.visible {
            return Sight::At(n.frame);
        }
        let holds = |a: &&Area| a.group == n.group.as_deref().unwrap_or("window");
        let above = v.areas.iter().find(holds).map(|a| a.frame.y);
        Sight::Beyond(if above.is_some_and(|y| n.frame.y < y) {
            Direction::Up
        } else {
            Direction::Down
        })
    }
}

impl Draw for Sim {
    fn draw(&self, marks: Vec<Mark>) {
        let mut inner = lock(&self.inner);
        for m in &marks {
            if inner.marks.iter().any(|old| old.id == m.id) {
                continue;
            }
            let (key, name) = match &m.at {
                Anchor::Element(r) | Anchor::Way(r, _) => inner.called(*r),
                Anchor::Menu { path, .. } => (String::new(), path.join(" > ")),
                Anchor::Window => Default::default(),
            };
            inner.mac.drawn.push(Drawn {
                shape: m.shape,
                key,
                name,
                note: m.note.clone(),
                number: m.number,
                is_step: m.is_step,
            });
        }
        inner.marks = marks;
    }

    fn tick(&self, id: u32) {
        lock(&self.inner).marks.retain(|m| m.id != id);
    }

    fn sights(&self) -> Vec<(u32, Sight)> {
        let inner = lock(&self.inner);
        let seen = |m: &Mark| match &m.at {
            Anchor::Element(r) => inner.sight(*r),
            // The end counts, because that is where the hand has to go.
            Anchor::Way(_, to) => inner.sight(*to),
            Anchor::Menu { .. } => Sight::At(MENU_BAR),
            Anchor::Window => {
                let front = inner.mac.front_view();
                front.map_or(Sight::Gone, |v| Sight::At(v.win.frame))
            }
        };
        inner.marks.iter().map(|m| (m.id, seen(m))).collect()
    }
}

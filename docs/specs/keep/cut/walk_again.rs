// Cut from the plan, see PLAN.md. Reads only those parts of a window again that were drawn again. Compiled and tested.

/// What an earlier walk found, for reading a window again of which only some parts look different.
pub(crate) struct Before<'a, H> {
    walk: &'a Walk<H>,
    by_key: HashMap<u64, Vec<usize>>,
    /// For each node, whether it and everything below it can be taken over as it is.
    is_same: Vec<bool>,
}

impl<'a, H> Before<'a, H> {
    /// `changed` are the parts of the screen that were drawn again since.
    pub fn new(walk: &'a Walk<H>, changed: &[Rect], key: impl Fn(&H) -> u64) -> Self {
        /// Focus rings and shadows are drawn around a control.
        const AROUND: f64 = 6.0;
        let hit = |f: Rect| {
            let near = Rect {
                x: f.x - AROUND,
                y: f.y - AROUND,
                w: f.w + 2.0 * AROUND,
                h: f.h + 2.0 * AROUND,
            };
            changed
                .iter()
                .any(|c| coords::intersect(near, *c).is_some())
        };
        let nodes = &walk.tree.nodes;
        // Without a place it cannot be told, so it is read.
        let mut is_same: Vec<bool> = nodes
            .iter()
            .map(|n| {
                n.facts
                    .frame
                    .is_some_and(|f| coords::area(f) > 0.0 && !hit(f))
            })
            .collect();
        // Parents come before their children, so this reaches every ancestor.
        for i in (0..nodes.len()).rev() {
            if let Some(p) = nodes[i].parent.filter(|_| !is_same[i]) {
                is_same[p] = false;
            }
        }
        let mut by_key: HashMap<u64, Vec<usize>> = HashMap::new();
        for (i, h) in walk.handles.iter().enumerate() {
            by_key.entry(key(h)).or_default().push(i);
        }
        Self {
            walk,
            by_key,
            is_same,
        }
    }

    fn find(&self, h: &H, key: u64) -> Option<usize>
    where
        H: PartialEq,
    {
        let all = self.by_key.get(&key)?;
        all.iter()
            .copied()
            .find(|i| self.is_same[*i] && self.walk.handles[*i] == *h)
    }
}

/// `walk`, but parts that still look the same are taken from an earlier one without asking the app.
pub(crate) fn walk_again<S: Source>(
    source: &S,
    root: S::Handle,
    before: &Before<'_, S::Handle>,
    key: impl Fn(&S::Handle) -> u64,
    limits: Limits,
) -> Result<Walk<S::Handle>, Fault>
where
    S::Handle: PartialEq,
{
    enum Next<H> {
        Known(usize),
        Read(H, bool),
    }
    let mut out = Walk {
        tree: Tree::default(),
        handles: vec![],
        partial: false,
    };
    let mut queue: VecDeque<(Option<usize>, Next<S::Handle>)> =
        VecDeque::from([(None, Next::Read(root, false))]);
    while let Some((parent, next)) = queue.pop_front() {
        if out.handles.len() >= limits.nodes || Instant::now() >= limits.deadline {
            out.partial = true;
            break;
        }
        let (handle, in_control) = match next {
            Next::Known(i) => {
                let old = &before.walk.tree.nodes[i];
                let index = out.tree.push(parent, old.facts.clone(), old.value.clone());
                out.handles.push(before.walk.handles[i].clone());
                queue.extend(old.children.iter().map(|c| (Some(index), Next::Known(*c))));
                continue;
            }
            Next::Read(h, c) => (h, c),
        };
        let facts = match source.facts(&handle) {
            Ok(facts) => facts,
            Err(fault) if out.handles.is_empty() => return Err(fault),
            Err(Fault::Denied | Fault::NoAnswer) => {
                out.partial = true;
                break;
            }
            Err(_) => continue,
        };
        let (name, kind) = facts.kind();
        if kind == Kind::Skip {
            continue;
        }
        let value = (role::has_value(name) && !facts.is_secure())
            .then(|| source.value(&handle, &facts))
            .flatten();
        let descend = has_readable_children(name, &facts, &out.tree, parent)
            && (in_control || is_in_view(&facts, limits.clip));
        let index = out.tree.push(parent, facts, value);
        out.handles.push(handle.clone());
        if !descend {
            continue;
        }
        match source.children(&handle, &out.tree.nodes[index].facts, limits.children) {
            Ok(children) => {
                out.partial |= children.len() >= limits.children;
                let in_control = in_control || kind == Kind::Control;
                queue.extend(children.into_iter().map(|h| {
                    let next = before
                        .find(&h, key(&h))
                        .map_or_else(|| Next::Read(h, in_control), Next::Known);
                    (Some(index), next)
                }));
            }
            Err(Fault::Denied | Fault::NoAnswer) => {
                out.partial = true;
                break;
            }
            Err(_) => {}
        }
    }
    Ok(out)
}

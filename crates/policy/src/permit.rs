use contract::{Epoch, Input};
use sha2::{Digest, Sha256};

/// Proof that policy allowed one exact input. The executor accepts nothing else.
///
/// Fields are private and there is no public constructor, so no other crate can make one.
/// It is neither `Clone` nor deserialisable, and executing it consumes it.
///
/// ```compile_fail
/// let p = policy::Permit { input: todo!(), epoch: todo!(), digest: todo!() };
/// ```
#[derive(Debug)]
pub struct Permit {
    input: Input,
    epoch: Epoch,
    digest: [u8; 32],
}

impl Permit {
    pub(crate) fn issue(input: Input, epoch: Epoch) -> Self {
        let digest = digest(&input, epoch);
        Self {
            input,
            epoch,
            digest,
        }
    }

    pub fn epoch(&self) -> Epoch {
        self.epoch
    }

    /// Matches the approval the person saw. Any change to target or content changes it.
    pub fn digest(&self) -> [u8; 32] {
        self.digest
    }

    /// Consume the permit to act once.
    pub fn redeem(self) -> (Input, Epoch) {
        (self.input, self.epoch)
    }
}

/// Binds an approval to one input in one epoch.
pub(crate) fn digest(input: &Input, epoch: Epoch) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(epoch.0.to_le_bytes());
    match serde_json::to_vec(input) {
        Ok(bytes) => h.update(bytes),
        // Cannot happen for `Input` today. The debug form still covers every field.
        Err(_) => h.update(format!("{input:?}")),
    }
    h.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_changes_with_content_and_epoch() {
        let app = |name: &str| contract::AppInfo {
            bundle_id: format!("test.{name}"),
            name: name.into(),
            pid: 1,
        };
        let key = |k: &str| Input::Key {
            app: app("Notes"),
            keys: k.into(),
        };
        let base = digest(&key("cmd+s"), Epoch(1));
        assert_eq!(base, digest(&key("cmd+s"), Epoch(1)));
        assert_ne!(base, digest(&key("cmd+w"), Epoch(1)));
        assert_ne!(base, digest(&key("cmd+s"), Epoch(2)));
        assert_eq!(Permit::issue(key("cmd+s"), Epoch(1)).digest(), base);
        let elsewhere = Input::Key {
            app: app("Mail"),
            keys: "cmd+s".into(),
        };
        assert_ne!(base, digest(&elsewhere, Epoch(1)), "another app");
    }
}

//! Decide from the actual operation, never a provider-supplied risk label.
//! A click on Send and a click on an ordinary tab look identical here.
use crate::provider::Action;
use tokio::sync::oneshot;

pub fn required(action: &Action, automatic: bool) -> bool {
    use Action::*;
    match action {
        Click { .. }
        | MultiClick { .. }
        | Drag { .. }
        | Key { .. }
        | Type { .. }
        | Scroll { .. }
        | Open { .. } => true,
        ReadText {}
        | SearchPage { .. }
        | WaitChange {}
        | FullScreen {}
        | Draw { .. }
        | Erase { .. } => !automatic,
        Done { .. } | Ask { .. } | Overlay { .. } | Mark { .. } => false,
    }
}

#[derive(Default)]
pub struct Gate {
    sequence: u64,
    pending: Option<oneshot::Sender<()>>,
    preview: Option<oneshot::Sender<bool>>,
}

impl Gate {
    pub fn request(&mut self) -> (u64, oneshot::Receiver<bool>, oneshot::Receiver<()>) {
        let (tx, rx) = oneshot::channel();
        self.sequence += 1;
        let (preview, ready) = oneshot::channel();
        self.pending = Some(tx);
        self.preview = Some(preview);
        (self.sequence, ready, rx)
    }

    pub fn rendered(&mut self, id: u64, fits: bool) {
        if self.sequence == id {
            if let Some(tx) = self.preview.take() {
                if !fits {
                    self.pending = None;
                }
                let _ = tx.send(fits);
            }
        }
    }

    pub fn clear(&mut self) {
        self.pending = None;
        self.preview = None;
    }

    pub fn resolve(&mut self, id: u64, allow: bool) -> Result<(), String> {
        if self.sequence != id || self.preview.is_some() {
            return Err("Esta solicitação não está mais ativa.".into());
        }
        let tx = self.pending.take().ok_or("Nenhuma ação pendente.")?;
        if allow {
            tx.send(()).map_err(|_| "Ação cancelada.")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_cannot_authorize_input_or_launches() {
        for action in [
            Action::Click { x: 0.5, y: 0.3 },
            Action::MultiClick {
                x: 0.5,
                y: 0.3,
                count: 2,
            },
            Action::Drag {
                x: 0.5,
                y: 0.3,
                to_x: 0.4,
                to_y: 0.8,
            },
            Action::Type {
                text: "hello".into(),
            },
            Action::Key {
                key: "cmd+delete".into(),
            },
            Action::Key {
                key: "enter".into(),
            },
            Action::Scroll { delta: 1 },
            Action::Open { app: "Mail".into() },
        ] {
            assert!(required(&action, true));
            assert!(required(&action, false));
        }
        assert!(!required(&Action::ReadText {}, true));
        assert!(required(&Action::ReadText {}, false));
        assert!(!required(&Action::Ask { text: "OK?".into() }, false));
    }

    #[test]
    fn decisions_are_single_use_and_stale_ids_cannot_release_a_new_step() {
        let mut gate = Gate::default();
        let (first, _, mut old) = gate.request();
        gate.clear();
        assert!(old.try_recv().is_err());
        let (second, _ready, mut current) = gate.request();
        gate.rendered(second, true);
        assert!(gate.resolve(first, true).is_err());
        gate.resolve(second, true).unwrap();
        assert_eq!(current.try_recv(), Ok(()));
        assert!(gate.resolve(second, true).is_err());
    }

    #[test]
    fn missing_or_clipped_preview_never_allows_input() {
        let mut gate = Gate::default();
        let (id, mut ready, mut rx) = gate.request();
        gate.rendered(id + 1, true);
        assert!(gate.resolve(id, true).is_err());
        gate.rendered(id, false);
        assert_eq!(ready.try_recv(), Ok(false));
        assert!(gate.resolve(id, true).is_err());
        assert_eq!(rx.try_recv(), Err(oneshot::error::TryRecvError::Closed));
    }

    #[test]
    fn denial_and_expired_receivers_fail_closed() {
        let mut gate = Gate::default();
        let (id, _ready, mut rx) = gate.request();
        gate.rendered(id, true);
        gate.resolve(id, false).unwrap();
        assert_eq!(rx.try_recv(), Err(oneshot::error::TryRecvError::Closed));
        let (id, _ready, rx) = gate.request();
        gate.rendered(id, true);
        drop(rx);
        assert!(gate.resolve(id, true).is_err());
    }
}

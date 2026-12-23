//! Release discovery and signed desktop package installation.
use crate::app::AppState;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page: String,
    pub package: Option<Package>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub url: String,
    pub sha256: String,
    pub size: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateState {
    #[default]
    Idle,
    Ready {
        release: Release,
        failed: bool,
    },
    Installing(Release),
}

mod release;

/// Check once when the application starts. Network failures leave normal startup intact.
pub fn install(state: AppState) {
    nsh_core::element::spawn(async move {
        if let Ok(Some(release)) = nsh_core::element::blocking(release::check).await {
            state.update.set(UpdateState::Ready {
                release,
                failed: false,
            });
        }
    });
}

pub fn start(state: AppState) {
    let UpdateState::Ready { release, .. } = state.update.get_untracked() else {
        return;
    };
    let Some(package) = release.package.clone() else {
        return;
    };
    if state.active_transfer.get_untracked().is_some()
        || state.approved_transfer.get_untracked().is_some()
    {
        return;
    }
    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    {
        state.update.set(UpdateState::Installing(release.clone()));
        nsh_core::element::spawn(async move {
            let result = nsh_core::element::blocking(move || self::release::apply(package)).await;
            match result {
                Ok(Ok(())) => nsh_core::element::desktop::restart(),
                result => {
                    log::warn!("Application update failed: {result:?}");
                    state.update.set(UpdateState::Ready {
                        release,
                        failed: true,
                    });
                }
            }
        });
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    let _ = package;
}

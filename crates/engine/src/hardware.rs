//! What this Mac can run, and why, in words a person can follow.

use crate::{
    EngineKind,
    catalogue::{Catalogue, Model, Tier},
};
use objc2::rc::autoreleasepool;
use objc2_foundation::{
    NSNumber, NSString, NSURL, NSURLVolumeAvailableCapacityForImportantUsageKey,
};
use objc2_metal::{MTLCreateSystemDefaultDevice, MTLDevice};
use serde::Serialize;
use std::{ffi::CStr, io, path::Path};

// Without CoreGraphics in the process, macOS reports no default Metal device.
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {}

pub const GIB: u64 = 1 << 30;
/// Left free on the disk after a download, so that macOS keeps room for swap and updates.
pub const DISK_RESERVE: u64 = 10 * GIB;
/// Context, image buffers and the engine itself, on top of the weights.
const WORKING_ROOM: u64 = 3 * GIB / 2;

#[derive(Debug, thiserror::Error)]
pub enum HardwareError {
    #[error("macOS did not report {what}: {source}")]
    Sysctl {
        what: &'static str,
        source: io::Error,
    },
    #[error("free disk space is unknown: {0}")]
    Disk(io::Error),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Hardware {
    /// For example `Apple M5 Pro`.
    pub chip: String,
    /// The number after the M, if this is an M-series chip.
    pub generation: Option<u8>,
    pub memory_bytes: u64,
    /// Memory Metal lets one process use well. Zero when there is no usable GPU.
    pub gpu_budget_bytes: u64,
    pub macos: (u16, u16),
    pub free_disk_bytes: u64,
}

impl Hardware {
    /// Reads only public system values, and needs no permission.
    pub fn probe(models_dir: &Path) -> Result<Self, HardwareError> {
        let chip = sysctl_string(c"machdep.cpu.brand_string", "the chip name")?;
        Ok(Self {
            generation: generation(&chip),
            chip,
            memory_bytes: sysctl_u64(c"hw.memsize", "the memory size")?,
            gpu_budget_bytes: MTLCreateSystemDefaultDevice()
                .map_or(0, |d| d.recommendedMaxWorkingSetSize()),
            macos: version(&sysctl_string(
                c"kern.osproductversion",
                "the macOS version",
            )?),
            free_disk_bytes: available_space(models_dir).map_err(HardwareError::Disk)?,
        })
    }

    pub fn tier(&self) -> Option<Tier> {
        // Compare in between the sizes Apple sells: 36 GB counts as 32, and 18 GB as 16.
        Some(match self.memory_bytes / GIB {
            0..15 => return None,
            15..23 => Tier::Gb16,
            23..31 => Tier::Gb24,
            31..47 => Tier::Gb32,
            47..63 => Tier::Gb48,
            _ => Tier::Gb64,
        })
    }

    /// Whether macOS lets the graphics processor hold this model and what it needs beside it.
    pub fn fits(&self, model: &Model) -> bool {
        model.resident_bytes + WORKING_ROOM <= self.gpu_budget_bytes
    }

    /// Whether this model belongs on a Mac with more memory, for example after a move to a new one. A model for a Mac of this
    /// size is never judged here, because it may well work although macOS has a little less to give than usual.
    pub fn is_too_small_for(&self, model: &Model) -> bool {
        self.gpu_budget_bytes > 0 && !self.fits(model) && self.tier().is_none_or(|t| t < model.tier)
    }

    /// Splash needs M3 or newer and macOS 26.4 or later.
    pub fn runs_splash(&self) -> bool {
        self.generation.is_some_and(|g| g >= 3) && self.macos >= (26, 4)
    }
}

/// Bytes on the volume that holds, or will hold, `path` which nothing takes up at this moment.
pub fn free_space(path: &Path) -> io::Result<u64> {
    let stat = nix::sys::statvfs::statvfs(existing(path))?;
    Ok(u64::from(stat.blocks_available()) * stat.fragment_size())
}

/// The same with what macOS clears away by itself as soon as something needs the room, such as copies of what is in iCloud.
/// This is what the Finder shows. Asks macOS, so it is not for every megabyte of a download.
pub fn available_space(path: &Path) -> io::Result<u64> {
    let free = free_space(path)?;
    let available = autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&existing(path).to_string_lossy()));
        let mut value = None;
        // SAFETY: the key is a constant of macOS, and `value` is a place for one object.
        unsafe {
            url.getResourceValue_forKey_error(
                &mut value,
                NSURLVolumeAvailableCapacityForImportantUsageKey,
            )
        }
        .ok()?;
        u64::try_from(value?.downcast::<NSNumber>().ok()?.as_i64()).ok()
    });
    // Some volumes have no answer to this, or answer 0.
    Ok(free.max(available.unwrap_or(0)))
}

fn existing(path: &Path) -> &Path {
    path.ancestors()
        .find(|p| p.exists())
        .unwrap_or(Path::new("/"))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Problem {
    TooLittleMemory,
    NoGpu,
    /// `need` includes the reserve that stays free.
    TooLittleDisk {
        need: u64,
        have: u64,
    },
}

#[derive(Clone, Debug)]
pub struct Recommendation<'a> {
    pub model: Option<&'a Model>,
    /// Engines to try, best first.
    pub engines: Vec<EngineKind>,
    /// Plain language, ready to show.
    pub reason: String,
    pub problem: Option<Problem>,
}

pub fn recommend<'a>(hw: &Hardware, catalogue: &'a Catalogue) -> Recommendation<'a> {
    let gb = hw.memory_bytes / GIB;
    let refuse = |problem, reason| Recommendation {
        model: None,
        engines: vec![],
        reason,
        problem: Some(problem),
    };
    let Some(top) = hw.tier() else {
        return refuse(
            Problem::TooLittleMemory,
            format!("This Mac has {gb} GB of memory. The smallest model needs a Mac with 16 GB."),
        );
    };
    if hw.gpu_budget_bytes == 0 {
        return refuse(
            Problem::NoGpu,
            "macOS reports no usable graphics processor, so the model cannot run here.".into(),
        );
    }
    let tiers = [Tier::Gb64, Tier::Gb48, Tier::Gb32, Tier::Gb24, Tier::Gb16];
    let Some(model) = tiers
        .into_iter()
        .filter(|t| *t <= top)
        .filter_map(|t| catalogue.recommended(t))
        .find(|m| hw.fits(m))
    else {
        let budget = hw.gpu_budget_bytes / GIB;
        return refuse(
            Problem::TooLittleMemory,
            format!(
                "macOS lets the graphics processor use {budget} GB here, which is too little for every model."
            ),
        );
    };

    let engines = crate::select::order(hw, &model.engines);
    let mut reason = format!(
        "{} suits this Mac: {} with {gb} GB of memory. {}",
        model.name, hw.chip, model.note
    );
    if model.tier < top {
        reason.push_str(" The usual choice for this much memory is larger than macOS currently lets the graphics processor use.");
    }
    if engines.first() == Some(&EngineKind::Llama) && model.engines.contains(&EngineKind::Splash) {
        reason.push_str(
            " Steps will be about three times slower than on an M3 or newer with macOS 26.4.",
        );
    }
    let need = model
        .files_for(&engines)
        .iter()
        .map(|f| f.bytes)
        .sum::<u64>()
        + DISK_RESERVE;
    let problem = (need > hw.free_disk_bytes).then_some(Problem::TooLittleDisk {
        need,
        have: hw.free_disk_bytes,
    });
    if problem.is_some() {
        reason.push_str(&format!(
            " It needs {} GB of free disk space, and {} GB is free.",
            need.div_ceil(GIB),
            hw.free_disk_bytes / GIB
        ));
    }
    Recommendation {
        model: Some(model),
        engines,
        reason,
        problem,
    }
}

fn generation(chip: &str) -> Option<u8> {
    let digits = chip.strip_prefix("Apple M")?;
    digits
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

fn version(text: &str) -> (u16, u16) {
    let mut parts = text.split('.').map(|p| p.parse().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0))
}

fn sysctl_raw(name: &CStr, buffer: &mut [u8]) -> io::Result<usize> {
    let mut len = buffer.len();
    // SAFETY: `name` is NUL-terminated, and `buffer` is writable for `len` bytes. Nothing is set.
    let status = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            buffer.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if status == 0 {
        Ok(len)
    } else {
        Err(io::Error::last_os_error())
    }
}

fn sysctl_string(name: &CStr, what: &'static str) -> Result<String, HardwareError> {
    let mut buffer = [0; 256];
    let len =
        sysctl_raw(name, &mut buffer).map_err(|source| HardwareError::Sysctl { what, source })?;
    Ok(String::from_utf8_lossy(&buffer[..len])
        .trim_end_matches('\0')
        .to_owned())
}

fn sysctl_u64(name: &CStr, what: &'static str) -> Result<u64, HardwareError> {
    let mut buffer = [0; 8];
    sysctl_raw(name, &mut buffer).map_err(|source| HardwareError::Sysctl { what, source })?;
    Ok(u64::from_ne_bytes(buffer))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mac(chip: &str, gb: u64, macos: (u16, u16)) -> Hardware {
        Hardware {
            chip: chip.into(),
            generation: generation(chip),
            memory_bytes: gb * GIB,
            gpu_budget_bytes: gb * GIB * 3 / 4,
            macos,
            free_disk_bytes: 500 * GIB,
        }
    }

    #[test]
    fn each_mac_gets_the_model_for_its_memory() {
        let c = Catalogue::built_in().unwrap();
        for (gb, id) in [
            (16, "ui-mate-9b-q4-k-m"),
            (18, "ui-mate-9b-q4-k-m"),
            (24, "agent-venus-35b-iq2-m"),
            (32, "holo4-35b-iq3-m"),
            (36, "holo4-35b-iq3-m"),
            (48, "agent-venus-35b-q4-k-m"),
            (128, "agent-venus-35b-q6-k"),
        ] {
            let r = recommend(&mac("Apple M5", gb, (27, 3)), &c);
            assert_eq!(r.model.map(|m| m.id.as_str()), Some(id), "{gb} GB");
            assert_eq!(r.problem, None);
            assert!(r.reason.contains(&format!("{gb} GB")));
        }
        assert_eq!(
            recommend(&mac("Apple M3", 8, (27, 3)), &c).problem,
            Some(Problem::TooLittleMemory)
        );
    }

    #[test]
    fn splash_needs_both_a_new_chip_and_a_new_system() {
        assert!(mac("Apple M3 Max", 32, (26, 4)).runs_splash());
        assert!(mac("Apple M12", 32, (27, 0)).runs_splash());
        assert!(!mac("Apple M2 Ultra", 64, (27, 3)).runs_splash());
        assert!(!mac("Apple M5", 32, (26, 3)).runs_splash());
        assert!(!mac("Intel(R) Core(TM) i9", 32, (27, 3)).runs_splash());
        let r = recommend(
            &mac("Apple M2", 32, (27, 3)),
            &Catalogue::built_in().unwrap(),
        )
        .engines;
        assert_eq!(r, [EngineKind::Llama]);
    }

    #[test]
    fn a_small_gpu_budget_steps_down_and_a_full_disk_is_reported() {
        let c = Catalogue::built_in().unwrap();
        let mut hw = mac("Apple M5", 32, (27, 3));
        hw.gpu_budget_bytes = 18 * GIB;
        assert_eq!(recommend(&hw, &c).model.unwrap().tier, Tier::Gb24);
        hw.gpu_budget_bytes = 0;
        assert_eq!(recommend(&hw, &c).problem, Some(Problem::NoGpu));
        let mut hw = mac("Apple M5", 32, (27, 3));
        hw.free_disk_bytes = 20 * GIB;
        assert!(
            matches!(recommend(&hw, &c).problem, Some(Problem::TooLittleDisk { have, .. }) if have == 20 * GIB)
        );
    }

    #[test]
    fn only_a_model_for_a_larger_mac_is_too_large() {
        let c = Catalogue::built_in().unwrap();
        let (small, large) = (
            c.get("ui-mate-9b-q4-k-m").unwrap(),
            c.get("holo4-35b-iq3-m").unwrap(),
        );
        let mut hw = mac("Apple M5", 16, (27, 3));
        assert!(hw.is_too_small_for(large) && !hw.is_too_small_for(small));
        assert!(mac("Apple M5", 8, (27, 3)).is_too_small_for(large));
        hw.gpu_budget_bytes = 0;
        assert!(!hw.is_too_small_for(large), "macOS has not said anything");
        // It is for a Mac of this size, and worked here until now.
        let mut hw = mac("Apple M5", 32, (27, 3));
        hw.gpu_budget_bytes = 20 * GIB;
        assert!(!hw.fits(large) && !hw.is_too_small_for(large));
    }

    #[test]
    fn what_macos_can_clear_away_counts_as_room() {
        for path in ["/", "/nonexistent/models"] {
            let path = Path::new(path);
            // Other programs write meanwhile.
            assert!(available_space(path).unwrap() + GIB > free_space(path).unwrap());
        }
    }

    #[test]
    fn this_mac_can_be_probed() {
        let hw = Hardware::probe(Path::new("/nonexistent/models")).unwrap();
        assert!(hw.memory_bytes >= 8 * GIB && hw.gpu_budget_bytes <= hw.memory_bytes);
        assert!(hw.macos.0 >= 14 && hw.free_disk_bytes > 0 && !hw.chip.is_empty());
    }
}

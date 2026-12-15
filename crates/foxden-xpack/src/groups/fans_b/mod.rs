//! Fan and pump controllers: Corsair Commander Pro, Commander Core / Core XT, iCUE LINK hub,
//! Hydro Platinum / Pro XT / RGB Elite AIOs and ThermalTake Riing / LEDBOX controllers, plus
//! lighting for the ids FoxDen lacks (those, and Corsair Bragi peripherals).

mod bragi;
mod bragi_models;
mod cm_psu;
mod commander_duo;
mod commander_pro;
mod coolit;
mod corsair_psu;
mod modern;
mod msi_psu;
mod nzxt_psu;
mod platinum;
mod thermaltake;
mod util;

use foxden_fan::FanBackend;
use foxden_hid::registry::{Detector, Info};
use hidapi::HidApi;

pub fn detectors() -> Vec<&'static Detector> {
    thermaltake::DETECTORS
        .iter()
        .chain(platinum::DETECTORS.iter())
        .chain(bragi::DETECTORS.iter())
        .chain(commander_duo::DETECTORS.iter())
        .collect()
}

pub fn fan_ids() -> Vec<(u16, u16, &'static str)> {
    let mut v: Vec<_> = thermaltake::IDS
        .iter()
        .map(|&(pid, name)| (thermaltake::VID, pid, name))
        .collect();
    v.extend(
        commander_pro::IDS
            .iter()
            .map(|&(pid, name)| (commander_pro::VID, pid, name)),
    );
    v.extend(
        modern::IDS
            .iter()
            .map(|&(pid, name)| (modern::VID, pid, name)),
    );
    v.extend(
        coolit::IDS
            .iter()
            .map(|&(pid, name)| (coolit::VID, pid, name)),
    );
    v.extend(
        platinum::IDS
            .iter()
            .map(|&(pid, name, _)| (platinum::VID, pid, name)),
    );
    v.extend(
        cm_psu::IDS
            .iter()
            .map(|&(pid, name)| (cm_psu::VID, pid, name)),
    );
    v.extend(
        corsair_psu::IDS
            .iter()
            .map(|&(pid, name)| (corsair_psu::VID, pid, name)),
    );
    v.extend(
        msi_psu::IDS
            .iter()
            .map(|&(pid, name)| (msi_psu::VID, pid, name)),
    );
    v.extend(
        nzxt_psu::IDS
            .iter()
            .map(|&(pid, name)| (nzxt_psu::VID, pid, name)),
    );
    v
}

type Make = fn(&HidApi, &Info) -> Option<Box<dyn FanBackend>>;

/// Which family drives a collection, and how its physical device is keyed.
fn family(info: &Info) -> Option<(Make, String)> {
    if thermaltake::wants(info) {
        Some((thermaltake::hub, thermaltake::key(info)))
    } else if commander_pro::wants(info) {
        Some((commander_pro::hub, commander_pro::key(info)))
    } else if modern::wants(info) {
        Some((modern::hub, modern::key(info)))
    } else if coolit::wants(info) {
        Some((coolit::hub, coolit::key(info)))
    } else if platinum::wants(info) {
        Some((platinum::hub, platinum::key(info)))
    } else if cm_psu::wants(info) {
        Some((cm_psu::hub, cm_psu::key(info)))
    } else if corsair_psu::wants(info) {
        Some((corsair_psu::hub, corsair_psu::key(info)))
    } else if msi_psu::wants(info) {
        Some((msi_psu::hub, msi_psu::key(info)))
    } else if nzxt_psu::wants(info) {
        Some((nzxt_psu::hub, nzxt_psu::key(info)))
    } else {
        None
    }
}

pub fn fan_backends(api: &HidApi) -> Vec<Box<dyn FanBackend>> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for raw in foxden_hid::device_list(api).iter() {
        let info = Info::from_hidapi(raw);
        let Some((make, key)) = family(&info) else {
            continue;
        };
        if seen.contains(&key) {
            continue;
        }
        if let Some(hub) = make(api, &info) {
            seen.push(key);
            out.push(hub);
        }
    }
    out
}

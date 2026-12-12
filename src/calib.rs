//! Analog stick calibration (centre and range) stored in the controller itself.
//!
//! Clean-room implementation of the publicly documented, community reverse-engineered DualSense
//! calibration commands (as used by the open-source "DualShock Calibration GUI"):
//! feature report 0x82 starts / samples / ends a calibration routine, 0x83 reads its state;
//! 0x80 / 0x81 query, unlock and lock the controller's non-volatile storage (NVS).
//! While NVS is locked (the normal state) a calibration only lives in RAM and is undone when the
//! controller powers off; unlocking first makes the result permanent.
//! Every step's answer is checked and the routine stops at the first unexpected reply.
//!
//! DualShock 4 (same idea, different reports, as used by the open-source dualshock-tools "ds4-tools"):
//! feature 0x90 [op, 1, target] runs the routine, 0x91 and 0x92 report its state
//! (after begin/sample: 0x91 = 01 01 01, 0x92 = 01 01 FF; after store: 0x91 = 01 01 02, 0x92 = 01 01 01).
//! The range routine samples on its own while the sticks are turned; only the centre routine takes samples.
//! Storage: 0xA0 [10, 1, 0] = changes temporary, 0xA0 [10, 2, 3E 71 7F 89] = permanent; the state is read back by
//! writing 0x08 [FF, 00, 0C] and reading 0x11 (first data byte: 1 temporary, 0 permanent).
use crate::dualsense::Controller;
use std::time::Duration;

fn req(id: u8, data: &[u8]) -> Vec<u8> {
    let mut v = vec![0u8; 64];
    v[0] = id;
    v[1..1 + data.len()].copy_from_slice(data);
    v
}

fn hex(b: &[u8]) -> String { b.iter().take(8).map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ") }

fn is_ds4(c: &Controller) -> bool { c.info.kind.ds4() }

/// DualShock 4 version of a routine step; returns the state byte from 0x91.
fn step_ds4(c: &Controller, op: u8, target: u8, log: &mut Vec<String>) -> Result<u8, String> {
    let mut r1 = c.feature(Some(vec![0x90, op, 1, target]), Some(0x91))?;
    let mut r2 = c.feature(None, Some(0x92))?;
    // storing can take a moment: while 0x91 still says "running" (state 1), poll it before judging the answer
    if op == 2 {
        for _ in 0..20 {
            if r1.get(3) != Some(&1) { break; }
            std::thread::sleep(Duration::from_millis(100));
            r1 = c.feature(None, Some(0x91))?;
            r2 = c.feature(None, Some(0x92))?;
        }
    }
    log.push(format!("0x90 [{op},1,{target}] -> 0x91 {} · 0x92 {}", hex(&r1), hex(&r2)));
    let d1 = r1.get(1..4).unwrap_or(&[]);
    let d2 = r2.get(1..4).unwrap_or(&[]);
    let (want1, want2): ([u8; 3], [u8; 3]) = if op == 2 { ([1, target, 2], [1, target, 1]) } else { ([1, target, 1], [1, target, 0xff]) };
    if r1.first() != Some(&0x91) || d1 != want1 || d2 != want2 {
        return Err(format!("unexpected answer 0x91 {} / 0x92 {} (the controller refused the command; genuine Sony DualShock 4 only, clones usually don't support calibration)", hex(&r1), hex(&r2)));
    }
    Ok(d1[2])
}

/// target: 1 = stick centre, 2 = stick range. op: 1 begin, 2 end, 3 sample.
fn step(c: &Controller, op: u8, target: u8, log: &mut Vec<String>) -> Result<u8, String> {
    if is_ds4(c) { return step_ds4(c, op, target, log); }
    let r = c.feature(Some(req(0x82, &[op, 1, target])), Some(0x83))?;
    log.push(format!("0x82 [{op},1,{target}] -> 0x83 {}", hex(&r)));
    if r.len() < 4 || r[0] != 0x83 || r[1] != 0x01 || r[2] != target {
        return Err(format!("unexpected answer {} (the controller refused the command; it may need a firmware update)", hex(&r)));
    }
    Ok(r[3])
}

pub fn center_begin(c: &Controller, log: &mut Vec<String>) -> Result<(), String> { step(c, 1, 1, log).map(|_| ()) }
pub fn center_sample(c: &Controller, log: &mut Vec<String>) -> Result<(), String> { step(c, 3, 1, log).map(|_| ()) }
pub fn center_end(c: &Controller, log: &mut Vec<String>) -> Result<(), String> {
    let st = step(c, 2, 1, log)?;
    if st != 2 { return Err(format!("centre calibration did not complete (state {st})")); }
    Ok(())
}
pub fn range_begin(c: &Controller, log: &mut Vec<String>) -> Result<(), String> { step(c, 1, 2, log).map(|_| ()) }
pub fn range_end(c: &Controller, log: &mut Vec<String>) -> Result<(), String> {
    let mut st = step(c, 2, 2, log)?;
    if is_ds4(c) { return Ok(()); } // step_ds4 already waited for and checked the stored state
    // the controller finishes processing the range in the background; poll until it reports done
    for _ in 0..20 {
        if st == 2 { return Ok(()); }
        std::thread::sleep(Duration::from_millis(100));
        let r = c.feature(None, Some(0x83))?;
        st = r.get(3).copied().unwrap_or(0);
    }
    Err(format!("range calibration did not complete (state {st})"))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Nvs { Locked, Unlocked, Unknown(u32) }

pub fn nvs_status(c: &Controller, log: &mut Vec<String>) -> Result<Nvs, String> {
    if is_ds4(c) {
        let r = c.feature(Some(vec![0x08, 0xff, 0x00, 0x0c]), Some(0x11))?;
        log.push(format!("0x08 [FF,00,0C] -> 0x11 {}", hex(&r)));
        return Ok(match r.get(1) { Some(1) => Nvs::Locked, Some(0) => Nvs::Unlocked, Some(x) => Nvs::Unknown(*x as u32), None => return Err("short storage status reply".into()) });
    }
    let r = c.feature(Some(req(0x80, &[3, 3])), Some(0x81))?;
    log.push(format!("0x80 [3,3] -> 0x81 {}", hex(&r)));
    if r.len() < 5 { return Err("short NVS status reply".into()); }
    let v = u32::from_be_bytes([r[1], r[2], r[3], r[4]]);
    // values as used by the open-source DualShock Calibration tools (dualshock-tools):
    // 0x03030201 locked (normal), 0x03030200 unlocked (permanent writes open), 0x15010100 saved, waiting for a restart
    Ok(match v {
        0x0303_0201 | 0x1501_0100 => Nvs::Locked,
        0x0303_0200 => Nvs::Unlocked,
        x => Nvs::Unknown(x),
    })
}
pub fn nvs_unlock(c: &Controller, log: &mut Vec<String>) -> Result<(), String> {
    if is_ds4(c) {
        c.feature(Some(vec![0xa0, 10, 2, 0x3e, 0x71, 0x7f, 0x89]), None)?;
        log.push("DS4 storage set to permanent (0xA0 0A 02 3E717F89)".into());
        return Ok(());
    }
    let r = c.feature(Some(req(0x80, &[3, 2, 101, 50, 64, 12])), Some(0x81))?;
    log.push(format!("NVS unlock -> 0x81 {}", hex(&r)));
    Ok(())
}
pub fn nvs_lock(c: &Controller, log: &mut Vec<String>) -> Result<(), String> {
    if is_ds4(c) {
        c.feature(Some(vec![0xa0, 10, 1, 0]), None)?;
        log.push("DS4 storage set back to temporary (0xA0 0A 01 00)".into());
        return Ok(());
    }
    let r = c.feature(Some(req(0x80, &[3, 1])), Some(0x81))?;
    log.push(format!("NVS lock -> 0x81 {}", hex(&r)));
    Ok(())
}

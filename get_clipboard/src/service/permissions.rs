use anyhow::{Context, Result};
use std::process::Command;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
}

pub fn check_accessibility() -> bool {
    // SAFETY: takes no arguments and only reads the trust state of this process.
    unsafe { AXIsProcessTrusted() }
}

pub fn request_accessibility() -> Result<()> {
    Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .status()
        .context("Failed to open System Settings")?;
    Ok(())
}

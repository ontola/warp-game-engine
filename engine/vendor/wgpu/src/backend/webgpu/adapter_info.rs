#[cfg(test)]
extern crate alloc;

use alloc::{format, string::String};

/// Browsers can hide the adapter description while exposing its vendor and architecture.
pub(crate) fn adapter_name(description: String, vendor: &str, architecture: &str) -> String {
    if !description.trim().is_empty() {
        return description;
    }
    match (vendor.trim(), architecture.trim()) {
        ("", name) | (name, "") => name.into(),
        (vendor, architecture) => format!("{vendor} {architecture}"),
    }
}

#[cfg(test)]
mod tests {
    use super::adapter_name;

    #[test]
    fn preserves_nonempty_descriptions_verbatim() {
        let name = " NVIDIA GeForce RTX 5070 Ti ";
        assert_eq!(adapter_name(name.into(), "nvidia", "blackwell"), name);
    }

    #[test]
    fn falls_back_to_the_exposed_fields() {
        assert_eq!(
            adapter_name("".into(), "nvidia", "blackwell"),
            "nvidia blackwell"
        );
        assert_eq!(adapter_name(" ".into(), " amd ", ""), "amd");
        assert_eq!(adapter_name("".into(), "", " xe "), "xe");
        assert_eq!(adapter_name("".into(), "", ""), "");
    }
}

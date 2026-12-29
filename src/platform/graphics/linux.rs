use super::Adapter;
use std::{collections::BTreeMap, fs, path::Path};

pub(super) fn discrete() -> Vec<Adapter> {
    adapters(
        Path::new("/proc/driver/nvidia/gpus"),
        Path::new("/sys/bus/pci/devices"),
        &["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"],
    )
}

fn adapters(nvidia: &Path, pci: &Path, databases: &[&str]) -> Vec<Adapter> {
    // Keep the driver's precise model when the same adapter also has a PCI
    // entry. Identical cards in different slots must remain separate.
    let mut names = BTreeMap::new();
    for entry in fs::read_dir(nvidia).into_iter().flatten().flatten() {
        let Ok(info) = fs::read_to_string(entry.path().join("information")) else {
            continue;
        };
        let field = |key: &str| {
            info.lines()
                .find_map(|line| line.strip_prefix(key))
                .map(str::trim)
        };
        if let (Some("PCIe"), Some(model)) = (field("Bus Type:"), field("Model:")) {
            if !model.is_empty() && !model.eq_ignore_ascii_case("unknown") {
                // Older driver descriptions can omit the vendor prefix.
                let model = model.strip_prefix("NVIDIA ").unwrap_or(model);
                names.insert(entry.file_name(), format!("NVIDIA {model}"));
            }
        }
    }

    let ids = std::cell::OnceCell::new();
    for entry in fs::read_dir(pci).into_iter().flatten().flatten() {
        if names.contains_key(&entry.file_name()) {
            continue;
        }
        let path = entry.path();
        let read = |key: &str| fs::read_to_string(path.join(key)).unwrap_or_default();
        if !read("class").starts_with("0x03") || path.join("physfn").exists() {
            continue;
        }
        let vendor = read("vendor");
        let device = read("device");
        let vendor = vendor.trim().trim_start_matches("0x");
        let device = device.trim().trim_start_matches("0x");
        if !matches!(vendor, "1002" | "10de" | "8086") || device.len() != 4 {
            continue;
        }
        let db = ids.get_or_init(|| {
            databases
                .iter()
                .find_map(|file| fs::read_to_string(file).ok())
                .unwrap_or_default()
        });
        let model = pci_name(db, vendor, device).unwrap_or_default();
        // Shared system memory may also be reported as VRAM on an APU.
        // amdgpu omits board_info and pcie_bw on APUs. Check only their
        // presence, never read a counter.
        let brand = match vendor {
            "1002"
                if path.join("board_info").exists()
                    || path.join("pcie_bw").exists()
                    || numbered(model, "Radeon RX ") =>
            {
                "AMD"
            }
            "10de"
                if ["GeForce RTX", "GeForce GTX", "GeForce MX", "Quadro", "RTX "]
                    .iter()
                    .any(|series| model.contains(*series)) =>
            {
                "NVIDIA"
            }
            "8086" if numbered(model, "Arc A") || numbered(model, "Arc B") => "Intel",
            _ => continue,
        };
        let label = if model.is_empty() {
            format!("{brand} PCI {device}")
        } else if model.starts_with(brand) {
            model.to_owned()
        } else {
            format!("{brand} {model}")
        };
        names.insert(entry.file_name(), label);
    }
    names
        .into_iter()
        .map(|(slot, name)| Adapter {
            name,
            pci: slot.to_string_lossy().into_owned(),
        })
        .collect()
}

fn numbered(model: &str, series: &str) -> bool {
    model
        .split_once(series)
        .and_then(|(_, rest)| rest.as_bytes().first())
        .is_some_and(u8::is_ascii_digit)
}

fn pci_name<'a>(db: &'a str, vendor: &str, device: &str) -> Option<&'a str> {
    let mut matched = false;
    for line in db.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !line.starts_with('\t') {
            if matched {
                break;
            }
            matched = line.split_whitespace().next() == Some(vendor);
        } else if matched && !line.starts_with("\t\t") {
            let Some(name) = line[1..].strip_prefix(device) else {
                continue;
            };
            let name = name.trim();
            return Some(
                name.split_once('[')
                    .and_then(|(_, label)| label.strip_suffix(']'))
                    .unwrap_or(name),
            );
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_graphics_ignore_integrated_and_keep_distinct_slots() {
        let root = tempfile::tempdir().unwrap();
        let pci = root.path().join("pci");
        let nvidia = root.path().join("nvidia");
        let db = root.path().join("pci.ids");
        fs::write(
            &db,
            "1002  AMD\n\t1234  Radeon Graphics\n\t4321  Navi [Radeon RX 6000]\n\
             10de  NVIDIA\n\t1111  Chip [GeForce RTX 4000]\n\
             8086  Intel\n\t1234  Arc Graphics\n\t4321  DG2 [Arc A750]\n",
        )
        .unwrap();
        let ids = [db.to_str().unwrap()];
        let add = |slot: &str, vendor: &str, device: &str| {
            let path = pci.join(slot);
            fs::create_dir_all(&path).unwrap();
            fs::write(path.join("class"), "0x030000\n").unwrap();
            fs::write(path.join("vendor"), format!("0x{vendor}\n")).unwrap();
            fs::write(path.join("device"), format!("0x{device}\n")).unwrap();
        };
        add("a", "8086", "1234");
        add("b", "1002", "1234");
        fs::write(pci.join("b/mem_info_vram_total"), "4294967296").unwrap();
        assert!(adapters(&nvidia, &pci, &ids).is_empty());
        add("vf", "1002", "4321");
        fs::create_dir(pci.join("vf/physfn")).unwrap();
        add("audio", "10de", "1111");
        fs::write(pci.join("audio/class"), "0x040300").unwrap();
        assert!(adapters(&nvidia, &pci, &ids).is_empty());
        add("c", "10de", "1111");
        add("d", "1002", "4321");
        add("e", "8086", "4321");
        add("f", "10de", "1111");
        for (slot, model) in [("c", "NVIDIA Test Laptop GPU"), ("g", "Test Laptop GPU")] {
            fs::create_dir_all(nvidia.join(slot)).unwrap();
            fs::write(
                nvidia.join(slot).join("information"),
                format!("Model:\t {model}\nBus Type: PCIe\n"),
            )
            .unwrap();
        }
        let devices = adapters(&nvidia, &pci, &ids);
        assert_eq!(
            devices.iter().map(|d| d.pci.as_str()).collect::<Vec<_>>(),
            ["c", "d", "e", "f", "g"]
        );
        assert_eq!(
            devices.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(),
            [
                "NVIDIA Test Laptop GPU",
                "AMD Radeon RX 6000",
                "Intel Arc A750",
                "NVIDIA GeForce RTX 4000",
                "NVIDIA Test Laptop GPU"
            ]
        );
        fs::write(pci.join("d/board_info"), "type : cem").unwrap();
        assert_eq!(
            adapters(&nvidia, &pci, &[])
                .into_iter()
                .map(|d| d.name)
                .collect::<Vec<_>>(),
            [
                "NVIDIA Test Laptop GPU",
                "AMD PCI 4321",
                "NVIDIA Test Laptop GPU"
            ]
        );
    }
}

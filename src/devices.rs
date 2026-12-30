//! Audiogeräte auflisten und gespeicherte Geräte wiederfinden.

use crate::model::DevRef;
use wasapi::{DeviceEnumerator, Direction};

#[derive(Clone, Debug, PartialEq)]
pub struct DevInfo {
    pub id: String,
    pub name: String,
    pub default: bool,
    /// Virtuelles Kabel (VB-CABLE, VoiceMeeter ...)
    pub cable: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct DevList {
    pub inputs: Vec<DevInfo>,
    pub outputs: Vec<DevInfo>,
}

fn is_cable(name: &str) -> bool {
    let n = name.to_lowercase();
    ["vb-audio", "cable input", "cable output", "voicemeeter", "virtual audio cable", "virtual cable", "vac "]
        .iter()
        .any(|k| n.contains(k))
}

fn list(dir: Direction) -> Vec<DevInfo> {
    let mut out = vec![];
    let Ok(en) = DeviceEnumerator::new() else { return out };
    let def = en.get_default_device(dir).ok().and_then(|d| d.get_id().ok());
    let Ok(col) = en.get_device_collection(dir) else { return out };
    for i in 0..col.get_nbr_devices().unwrap_or(0) {
        let Ok(d) = col.get_device_at_index(i) else { continue };
        if let (Ok(id), Ok(name)) = (d.get_id(), d.get_friendlyname()) {
            out.push(DevInfo { default: def.as_ref() == Some(&id), cable: is_cable(&name), id, name });
        }
    }
    out
}

/// Muss auf einem Thread mit initialisiertem COM laufen.
pub fn scan() -> DevList {
    DevList { inputs: list(Direction::Capture), outputs: list(Direction::Render) }
}

impl DevInfo {
    pub fn to_ref(&self) -> DevRef {
        DevRef { id: self.id.clone(), name: self.name.clone() }
    }
}

/// Erst per ID suchen, dann per Name: nach dem Umstecken an einen anderen USB-Port ändert sich die ID.
pub fn find<'a>(list: &'a [DevInfo], want: &DevRef) -> Option<&'a DevInfo> {
    list.iter().find(|d| d.id == want.id).or_else(|| list.iter().find(|d| !want.name.is_empty() && d.name == want.name))
}

impl DevList {
    /// Hauptausgang: gewähltes Gerät, sonst das erste virtuelle Kabel.
    /// Niemals automatisch Lautsprecher, das gäbe eine Rückkopplung.
    pub fn main_out(&self, want: &Option<DevRef>) -> Option<&DevInfo> {
        match want {
            Some(r) => find(&self.outputs, r),
            None => self
                .outputs
                .iter()
                .filter(|d| d.cable)
                // Das normale VB-CABLE zuerst, egal ob es schon umbenannt ist; nie das 16-Kanal-Gerät
                .min_by_key(|d| {
                    let n = d.name.to_lowercase();
                    (crate::cable::is_16ch(&n), !n.contains("vb-audio virtual cable"), n)
                }),
        }
    }

    pub fn monitor_out(&self, want: &Option<DevRef>) -> Option<&DevInfo> {
        match want {
            Some(r) => find(&self.outputs, r),
            None => self.outputs.iter().find(|d| d.default && !d.cable).or_else(|| self.outputs.iter().find(|d| !d.cable)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(id: &str, name: &str, default: bool) -> DevInfo {
        DevInfo { id: id.into(), name: name.into(), default, cable: is_cable(name) }
    }

    #[test]
    fn picks_cable_and_never_speakers() {
        let mut l = DevList {
            inputs: vec![],
            outputs: vec![dev("a", "Kopfhörer (HyperX)", true), dev("b", "Lautsprecher", false)],
        };
        assert!(l.main_out(&None).is_none());
        l.outputs.push(dev("d", "CABLE In 16ch (VB-Audio Virtual Cable)", false));
        l.outputs.push(dev("c", "CABLE Input (VB-Audio Virtual Cable)", false));
        assert_eq!(l.main_out(&None).unwrap().id, "c");
        assert_eq!(l.monitor_out(&None).unwrap().id, "a");
        // Umbenannt und mit zweitem Kabel bleibt die Wahl dieselbe
        l.outputs.push(dev("e", "Mic-Tool intern (VB-Audio Cable B)", false));
        l.outputs[3].name = "Mic-Tool intern (VB-Audio Virtual Cable)".into();
        assert_eq!(l.main_out(&None).unwrap().id, "c");
        // Nach Umstecken: andere ID, gleicher Name
        let r = DevRef { id: "alt".into(), name: "Lautsprecher".into() };
        assert_eq!(l.monitor_out(&Some(r)).unwrap().id, "b");
    }
}

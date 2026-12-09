use crate::{
    ctm::Catalog,
    firmware::{Image, MapCalibration, Profile},
};

pub(crate) const IGNITION: [u8; 4] = [0x32, 0x28, 0x79, 0x9F];
pub(crate) const IDLE: [u8; 4] = [0xD5, 0x1C, 0xF6, 0x10];
pub(crate) const FAN_ON: [u8; 4] = [0x03, 0xD9, 0xCA, 0x09];
pub(crate) const FAN_OFF: [u8; 4] = [0xCE, 0xF5, 0x66, 0xCE];
pub(crate) const AIR_CHARGE: [u8; 4] = [0x4E, 0x7F, 0x9E, 0x27];

pub(crate) fn reference(profile: Profile) -> Catalog {
    let bytes = match profile {
        Profile::L19 => include_bytes!("../../../bins/J5V05L19_738.j5").as_slice(),
        Profile::I02 => include_bytes!("../../../bins/J5V13I02_0738.j5").as_slice(),
        _ => panic!("missing test map for {profile:?}"),
    };
    Catalog::parse(bytes).unwrap()
}

pub(crate) fn calibration(image: &Image, id: [u8; 4]) -> MapCalibration {
    let catalog = reference(image.profile());
    catalog.entries()[catalog.find(id).unwrap()]
        .numeric(image)
        .unwrap()
}

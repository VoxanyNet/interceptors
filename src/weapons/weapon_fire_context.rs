use crate::{player::Facing, weapons::weapon::weapon::WeaponOwner};

pub struct WeaponFireContext<> {
    pub facing: Facing,
    pub weapon_owner: WeaponOwner,
}
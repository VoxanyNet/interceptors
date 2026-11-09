use dyn_clone::DynClone;

use crate::items::Item;

#[typetag::serde(tag = "type")]
pub trait ItemSave: DynClone {
    // this will probably need ctx passed in
    fn load(&self) -> Box<dyn Item>;
}

dyn_clone::clone_trait_object!(ItemSave);

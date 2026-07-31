use dyn_clone::DynClone;

use crate::{TextureLoader, prop::Prop, space::Space};

#[typetag::serde(tag = "type")]
pub trait PropSave: DynClone {
    fn load(&self, 
        space: &mut Space, 
        textures: TextureLoader
    ) -> Box<dyn Prop>;
}

dyn_clone::clone_trait_object!(PropSave);
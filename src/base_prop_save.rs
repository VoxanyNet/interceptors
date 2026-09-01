use std::path::PathBuf;

use glamx::Pose2;
use rapier2d::prelude::RigidBodyType;
use serde::{Deserialize, Serialize};

use crate::{
    Owner, TextureLoader,
    base_prop::{BaseProp, Material, PropId},
    prop::Prop,
    prop_save::PropSave,
    space::Space,
};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BasePropSave {
    #[serde(default)]
    pub scale: f32,
    pub pos: Pose2,
    pub mass: f32,
    pub sprite_path: PathBuf,
    pub id: Option<PropId>,
    #[serde(default)]
    pub owner: Option<Owner>,
    #[serde(default)]
    pub material: Material,
    #[serde(default = "default_prop_name")]
    pub name: String,
    #[serde(default = "default_layer")]
    pub layer: u32,
    // only provide voxels if they have been modified from what the image would generate
    #[serde(default)]
    pub voxels: Option<Vec<glamx::IVec2>>,
    #[serde(default = "default_body_type")]
    pub rigid_body_type: RigidBodyType,
    #[serde(default)]
    pub removed_voxels: Vec<glamx::IVec2>,
    #[serde(default)]
    pub lifespan: Option<web_time::Duration>,
    #[serde(default = "default_sync_physics")]
    pub sync_physics: bool,
}

#[typetag::serde]
impl PropSave for BasePropSave {
    fn load(&self, space: &mut Space, textures: TextureLoader) -> Box<dyn Prop> {
        Box::new(self.inner_load(space, textures))
    }
}
impl BasePropSave {
    pub fn inner_load(&self, space: &mut Space, textures: TextureLoader) -> BaseProp {
        BaseProp::new(
            self.rigid_body_type,
            self.pos,
            self.voxels.clone(),
            self.id,
            self.sprite_path.clone(),
            self.material,
            self.owner,
            self.name.clone(),
            self.layer,
            self.mass,
            self.scale,
            Some(self.removed_voxels.clone()),
            self.lifespan,
            self.sync_physics,
            space,
            textures,
        )
    }
}

fn default_sync_physics() -> bool {
    true
}

fn default_body_type() -> RigidBodyType {
    RigidBodyType::Dynamic
}

fn default_prop_name() -> String {
    "Unnamed Prop".to_string()
}

fn default_layer() -> u32 {
    1
}

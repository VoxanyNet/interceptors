use std::path::PathBuf;

use delegate::delegate;
use macroquad::math::Rect;
use rapier2d::{dynamics::RigidBodyHandle, geometry::ColliderHandle};

use crate::{
    Owner, TextureLoader, TickContext,
    area::AreaContext,
    base_prop::{BaseProp, Material, PropId},
    prop::Prop,
    prop_save::PropSave,
    space::Space,
    texture_loader::ClientTextureLoader,
    weapons::bullet_impact_data::BulletImpactData,
};

pub struct BodyPartProp {
    pub base_prop: BaseProp,
}

impl BodyPartProp {
    pub fn new(
        pos: glamx::Pose2,
        space: &mut Space,
        textures: TextureLoader,
        sprite_path: PathBuf,
        layer: u32,
        mass: f32,
        scale: f32,
    ) -> Self {
        Self {
            base_prop: BaseProp::new(
                rapier2d::dynamics::RigidBodyType::Dynamic,
                pos,
                None,
                Some(PropId::new()),
                sprite_path,
                Material::Metal,
                None,
                "Body part".to_string(),
                layer,
                mass,
                scale,
                None,
                None,
                false,
                space,
                textures,
            ),
        }
    }
}

impl Prop for BodyPartProp {
    delegate! {
        to self.base_prop {
            fn layer(&self) -> u32;
            fn draw(&mut self, ctx: &mut TickContext, space: &mut Space);
            fn set_name(&mut self, name: &str);
            fn set_material(&mut self, new_material: Material);
            fn name(&self) -> String;
            fn rigid_body_handle(&self) -> RigidBodyHandle;
            fn collider_handle(&self) -> ColliderHandle;
            fn sprite_path(&self) -> PathBuf;
            fn tick(&mut self, area_context: &mut AreaContext, ctx: &mut TickContext);
            fn id(&self) -> PropId;
            fn should_despawn(&self) -> bool;
            fn despawn_callback(&mut self, space: &mut Space);
            fn last_ownership_change(&self) -> web_time::Instant;
            fn last_ownership_change_mut(&mut self) -> &mut web_time::Instant;
            fn owner(&self) -> Option<Owner>;
            fn owner_mut(&mut self) -> &mut Option<Owner>;
            fn save(&self, space: &Space) -> Box<dyn PropSave>;
            fn handle_bullet_impact(
                &mut self,
                ctx: &mut TickContext,
                area_context: &mut AreaContext,
                impact: &BulletImpactData,
            );
            fn removed_voxels(&self) -> &Vec<glamx::IVec2>;
            fn removed_voxels_mut(&mut self) -> &mut Vec<glamx::IVec2>;
            fn voxels_modified(&self) -> &bool;
            fn voxels_modified_mut(&mut self) -> &mut bool;
            fn last_received_position_update(&self) -> web_time::Instant;
            fn last_received_position_update_mut(&mut self) -> &mut web_time::Instant;
            fn mark_despawn(&mut self);
            fn draw_editor_context_menu(&self);
            fn update_menu(&mut self, space: &mut Space, camera_rect: &Rect, selected: bool, textures: &ClientTextureLoader);
            fn set_mass(&self, space: &mut Space, new_mass: f32);
        }
    }
}

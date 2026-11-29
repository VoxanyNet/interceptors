use downcast_rs::{Downcast, impl_downcast};
use macroquad::{color::Color, math::Vec2};

use crate::{
    TickContext,
    area::AreaContext,
    items::item_save::ItemSave,
    player::PlayerContext,
    space::Space,
    texture_loader::ClientTextureLoader,
    weapons::{ItemOwnerContext, Weapon},
};

pub mod item_save;
pub mod simple_prop_item;
pub mod wooden_box_item;

impl_downcast!(Item);

pub enum ConsumedStatus {
    Consumed,
    NotConsumed,
}
pub trait Item: Downcast {
    fn stackable(&self) -> bool;
    fn save(&self, space: &Space) -> Box<dyn ItemSave>;
    fn draw_preview(
        &self,
        ctx: &mut TickContext,
        size: f32,
        layer: u32,
        draw_pos: Vec2,
        color: Option<Color>,
        rotation: f32,
    );

    fn clone_item(
        &self
    ) -> Box<dyn Item>;

    fn use_released(
        &mut self,
        ctx: &mut TickContext,
        area_context: &mut AreaContext,
        weapon_owner_context: &mut ItemOwnerContext,
    ) -> ConsumedStatus;

    fn use_hold(
        &mut self,
        ctx: &mut TickContext,
        area_context: &mut AreaContext,
        weapon_owner_context: &mut ItemOwnerContext,
    ) -> ConsumedStatus;

    fn same(&self, other: &dyn Item) -> bool;

    /// Downcast to weapon
    fn as_weapon(&self) -> Option<&dyn Weapon>;

    /// Downcast to weapon mut
    fn as_weapon_mut(&mut self) -> Option<&mut dyn Weapon>;
    fn get_preview_resolution(&self, textures: &ClientTextureLoader, size: f32) -> Vec2;

    fn draw_active(&self, tick_context: &mut TickContext, space: &Space);

    fn name(&self) -> String;

    fn equip(
        &mut self,
        ctx: &mut TickContext,
        area_context: &mut AreaContext,
        player_context: &mut PlayerContext,
    );

    fn unequip(
        &mut self,
        ctx: &mut TickContext,
        area_context: &mut AreaContext,
        player_context: &mut PlayerContext,
    );

    fn tick(
        &mut self,
        ctx: &mut TickContext,
        area_context: &mut AreaContext,
        player_context: &mut PlayerContext,
    );
}

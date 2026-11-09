use core::f32;
use std::{collections::HashMap, f32::consts::PI, mem::take, path::{Path, PathBuf}, str::FromStr};

use cs_utils::drain_filter;
use glamx::{Pose2, Vec2, vec2};
use macroquad::{
    color::{BLACK, WHITE},
    input::{KeyCode, is_key_down, is_mouse_button_down, is_mouse_button_released, mouse_wheel},
    window::{screen_height, screen_width},
};
use rapier2d::prelude::{ImpulseJointHandle, RevoluteJointBuilder, RigidBody, RigidBodyVelocity};
use serde::{Deserialize, Serialize};

use crate::{
    ClientTickContext, DrawCommand, DrawRectangleParameters, DrawTextParameters, Owner, TextureLoader, TickContext, angle_weapon_to_mouse, area::{AreaContext, AreaId}, base_prop::{PropId, PropUpdateOwner}, body_part::BodyPart, dropped_item::{DroppedItem, RemoveDroppedItemUpdate}, get_angle_between_rapier_points, inventory::Inventory, items::{Item, item_save::ItemSave}, mouse_world_pos, props::body_part::body_part::BodyPartProp, rapier_mouse_world_pos, rapier_to_macroquad, space::Space, tile::Tile, updates::NetworkPacket, uuid_u64, weapons::{bullet_impact_data::BulletImpactData, weapon_type_save::WeaponTypeSave},
};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Copy, Hash, Eq)]
pub struct PlayerId {
    id: u64,
}

impl PlayerId {
    pub fn new() -> Self {
        Self { id: uuid_u64() }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub enum Facing {
    Right,
    Left,
}

pub struct ItemSlot {
    pub quantity: u32,
    pub item: Box<dyn Item>,
}

impl ItemSlot {
    pub fn save(&self, space: &Space) -> ItemSlotSave {
        ItemSlotSave {
            quantity: self.quantity,
            item: self.item.save(space),
        }
    }

    pub fn from_save(save: ItemSlotSave, _space: &mut Space, _textures: TextureLoader) -> ItemSlot {
        ItemSlot {
            quantity: save.quantity,
            item: save.item.load(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ItemSlotSave {
    quantity: u32,
    item: Box<dyn ItemSave>,
}

pub struct Player {
    pub desired_camera_width: f32,
    pub current_camera_width: f32,
    pub id: PlayerId,
    pub health: i32,
    pub ears: BodyPart,
    pub head: BodyPart,
    pub body: BodyPart,
    pub max_speed: Vec2,
    pub owner: Owner,
    pub previous_velocity: RigidBodyVelocity<f32>,
    pub ear_joint_handle: Option<ImpulseJointHandle>,
    pub head_joint_handle: Option<ImpulseJointHandle>,
    pub facing: Facing,
    pub cursor_pos_rapier: glamx::Vec2,
    pub previous_cursor_pos: glamx::Vec2,
    pub selected_item: usize,
    pub inventory: Inventory,
    pub junk: Vec<ItemSlot>, // you can hold unlimited junk
    pub last_changed_inventory_slot: web_time::Instant,
    pub previous_selected_item: usize,
    pub last_dash: web_time::Instant,
    pub previous_pos: Pose2,
    pub last_position_update: web_time::Instant,
    pub last_autofire: web_time::Instant,
    pub flying: bool,
    pub despawn: bool,
    pub move_right_toggle: bool,
    pub move_left_toggle: bool,
}

impl Player {
    pub fn mark_despawn(&mut self) {
        self.despawn = true;
    }

    pub fn despawn_callback(&mut self, ctx: &mut TickContext, area_context: &mut AreaContext) {
        self.ears.despawn(area_context.space);
        self.head.despawn(area_context.space);
        self.body.despawn(area_context.space);

        self.unequip_previous_weapon(ctx, area_context);
    }

    pub fn unequip_held_item(
        &mut self,
        ctx: &mut TickContext,
        area_context: &mut AreaContext,
        player_context: &mut PlayerContext,
    ) {
        if let Some(item_slot) = &mut self.inventory.items[self.selected_item] {
            item_slot.item.unequip(ctx, area_context, player_context);
        }
    }
    pub fn dash(&mut self, space: &mut Space) {
        if !is_key_down(KeyCode::LeftShift) {
            return;
        }

        if !(self.last_dash.elapsed().as_secs_f32() > 1.) {
            return;
        }

        let body = space.rigid_body_set.get_mut(self.body.body_handle).unwrap();

        if is_key_down(KeyCode::A) {
            body.apply_impulse(vec2(-1000000. * 0.4, 0.), true);

            self.last_dash = web_time::Instant::now();
        }

        if is_key_down(KeyCode::D) {
            body.apply_impulse(vec2(1000000. * 0.4, 0.), true);

            self.last_dash = web_time::Instant::now();
        }
    }

    pub fn equip_selected_item(&mut self, ctx: &mut TickContext, area_context: &mut AreaContext) {
        if self.previous_selected_item == self.selected_item {
            return;
        }

        let mut item_slot = take(&mut self.inventory.items[self.selected_item]);

        let player_context = &mut PlayerContext {
            id: &mut self.id,
            health: &mut self.health,
            ears: &mut self.ears,
            head: &mut self.head,
            body: &mut self.body,
            max_speed: &mut self.max_speed,
            owner: &mut self.owner,
            previous_velocity: &mut self.previous_velocity,
            head_joint_handle: &mut self.head_joint_handle,
            facing: &mut self.facing,
            cursor_pos_rapier: &mut self.cursor_pos_rapier,
            previous_cursor_pos: &mut self.previous_cursor_pos,
            selected_item: &mut self.selected_item,
            inventory: &mut self.inventory,
            junk: &mut self.junk,
            last_changed_inventory_slot: &mut self.last_changed_inventory_slot,
            previous_selected_item: &mut self.previous_selected_item,
            last_dash: &mut self.last_dash,
            previous_pos: &mut self.previous_pos,
            last_position_update: &mut self.last_position_update,
            last_autofire: &mut self.last_autofire,
            flying: &mut self.flying,
            despawn: &mut self.despawn,
            move_right_toggle: &mut self.move_right_toggle,
            move_left_toggle: &mut self.move_left_toggle,
            current_camera_width: &mut self.current_camera_width,
            desired_camera_width: &mut self.desired_camera_width,
        };
        match item_slot {
            Some(ref mut item_slot) => {
                item_slot.item.equip(ctx, area_context, player_context);
            }
            None => return,
        }

        self.inventory.items[self.selected_item] = item_slot;
    }

    pub fn pickup_item(
        &mut self,
        dropped_items: &mut Vec<DroppedItem>,
        space: &mut Space,
        ctx: &mut TickContext,
        area_id: AreaId,
    ) {
        let player_pos = space
            .rigid_body_set
            .get(self.body.body_handle)
            .unwrap()
            .position()
            .translation
            .clone();

        let mut picked_up_items = drain_filter(dropped_items, |dropped_item| {
            let item_pos = space
                .rigid_body_set
                .get(dropped_item.body)
                .unwrap()
                .position()
                .translation;

            let distance = item_pos - player_pos;

            if distance.length() < 50. {
                return true;
            }

            false
        });

        for item in &mut picked_up_items {
            item.mark_despawn();

            let packet = NetworkPacket::RemoveDroppedItemUpdate(RemoveDroppedItemUpdate {
                dropped_item_id: item.id.clone(),
                area_id,
            });

            ctx.send_network_packet(packet);
        }

        'drop_item_loop: for dropped_item in picked_up_items {
            for (item_slot_index, item_slot) in &mut self.inventory.items.iter_mut().enumerate() {
                match item_slot {
                    Some(item_slot) => {
                        // matching item
                        if item_slot.item.same(dropped_item.item.as_ref()) {
                            item_slot.quantity += 1;

                            let packet =
                                NetworkPacket::ItemSlotQuantityUpdate(ItemSlotQuantityUpdate {
                                    area_id: area_id,
                                    player_id: self.id,
                                    inventory_index: item_slot_index,
                                    quantity: item_slot.quantity, // we can only pick up one item at a time
                                });

                            ctx.send_network_packet(packet);
                        }

                        continue 'drop_item_loop;
                    }
                    None => {
                        *item_slot = Some(ItemSlot {
                            quantity: 1,
                            item: dropped_item.item,
                        });

                        let item_slot_save = match item_slot {
                            Some(item_slot) => Some(item_slot.save(space)),
                            None => None, // this shouldnt ever be None because we are picking up
                        };

                        let packet = NetworkPacket::ItemSlotUpdate(ItemSlotUpdate {
                            area_id,
                            player_id: self.id,
                            inventory_index: item_slot_index,
                            item_slot: item_slot_save,
                        });

                        ctx.send_network_packet(packet);

                        continue 'drop_item_loop;
                    }
                }
            }
        }
    }
    pub fn draw_hud(&self, _ctx: &mut TickContext) {}

    pub fn draw_inventory(&self, ctx: &mut TickContext, space: &Space) {
        let pos = space
            .rigid_body_set
            .get(self.body.body_handle)
            .unwrap()
            .position()
            .translation;

        let mpos = rapier_to_macroquad(pos);

        for (index, item) in self.inventory.items.iter().enumerate() {
            let (_slot_color, item_color) = match self.selected_item == index {
                true => {
                    let mut slot_color = BLACK;
                    let mut item_color = WHITE;
                    slot_color.a = 0.7;
                    item_color.a = 1.0;

                    (slot_color, item_color)
                }
                false => {
                    let mut slot_color = BLACK;
                    let mut item_color = WHITE;
                    slot_color.a = 0.2;
                    item_color.a = 0.7;

                    (slot_color, item_color)
                }
            };

            let slot_pos = Vec2 {
                x: (mpos.x + (index as f32 * 50.))
                    - ((50. * self.inventory.items.len() as f32) / 2.),
                y: mpos.y - 80.,
            };

            ctx.add_draw_command(
                1,
                DrawCommand::DrawRectangle(DrawRectangleParameters {
                    position: macroquad::math::Vec2 {
                        x: slot_pos.x,
                        y: slot_pos.y,
                    },
                    size: macroquad::math::Vec2 { x: 40., y: 40. },
                    offset: None,
                    rotation: None,
                    color: None,
                }),
            );

            // slightly offset the item to be more centered
            let item_preview_pos = macroquad::math::Vec2 {
                x: slot_pos.x + 5.,
                y: slot_pos.y + 5.,
            };

            match item {
                Some(item_slot) => {
                    item_slot.item.draw_preview(
                        ctx,
                        30.,
                        2,
                        item_preview_pos,
                        Some(item_color),
                        0.,
                    );

                    if item_slot.quantity > 1 {
                        ctx.add_draw_command(
                            1,
                            DrawCommand::DrawText(DrawTextParameters {
                                text: item_slot.quantity.to_string().clone(),
                                position: macroquad::math::Vec2 {
                                    x: item_preview_pos.x,
                                    y: item_preview_pos.y + 24.,
                                },
                                font_size: Some(24),
                                color: Some(WHITE),
                                font: Some(PathBuf::from("assets/fonts/CutePixel.ttf")),
                                rotation: None,
                            }),
                        );
                    }
                }
                None => {}
            }
        }
    }

    pub fn set_facing(&mut self, facing: Facing, area_id: AreaId, ctx: &mut ClientTickContext) {
        self.facing = facing;

        ctx.network_io
            .send_network_packet(NetworkPacket::PlayerFacingUpdate(PlayerFacingUpdate {
                area_id: area_id,
                id: self.id,
                facing: facing,
            }));
    }

    pub fn move_camera(&mut self, ctx: &mut ClientTickContext, area_context: &mut AreaContext) {
        let player_position = area_context
            .space
            .rigid_body_set
            .get(self.body.body_handle)
            .unwrap()
            .translation();
        let macroquad_player_position = rapier_to_macroquad(player_position);

        let _camera_to_screen_ratio = Vec2 {
            x: screen_width() / ctx.camera_rect.w,
            y: screen_height() / ctx.camera_rect.h,
        };

        let mouse_pos = mouse_world_pos(&ctx.camera_rect);

        let distance_from_center = Vec2::new(
            mouse_pos.x - (ctx.camera_rect.right() / 2.),
            mouse_pos.y - (ctx.camera_rect.bottom() / 2.),
        );

        let target_camera_pos = Vec2 {
            x: (macroquad_player_position.x - (ctx.camera_rect.right() / 2.))
                + distance_from_center.x,
            y: (macroquad_player_position.y - (ctx.camera_rect.bottom() / 2.))
                + distance_from_center.y,
        };

        if is_key_down(KeyCode::LeftControl) {
            log::debug!("updating camera");
            if mouse_wheel().1 < 0. {
                self.desired_camera_width += 30.;
            }

            if mouse_wheel().1 > 0. {
                self.desired_camera_width -= 30.;
            }
        }

        let camera_width_delta = self.desired_camera_width - self.current_camera_width;

        self.current_camera_width += camera_width_delta / 10.;

        let delta = Vec2::new(
            target_camera_pos.x - ctx.camera_rect.x,
            target_camera_pos.y - ctx.camera_rect.y,
        );

        ctx.camera_rect.x += delta.x / 10.;
        ctx.camera_rect.y += delta.y / 10.;

        let ratio = screen_height() / screen_width();
        ctx.camera_rect.w = self.current_camera_width;
        ctx.camera_rect.h = ctx.camera_rect.w * ratio;

        ctx.camera_rect.x = ctx.camera_rect.x as i32 as f32;
        ctx.camera_rect.y = ctx.camera_rect.y as i32 as f32;

        // camera cannot go below (above) this value
        //ctx.camera_rect.y = ctx.camera_rect.y.min(360.)
    }

    pub fn handle_bullet_impact(
        &mut self,
        ctx: &mut TickContext,
        area_context: &mut AreaContext
    ) {
 
        for impact in area_context.bullet_impact_queue.clone() {
            if impact.impacted_collider == self.head.collider_handle {
                self.handle_head_impact(ctx, area_context, impact);
            } else if impact.impacted_collider == self.body.collider_handle {
                self.handle_body_impact(ctx, area_context, impact);
            } 
        }
    
    }

    pub fn handle_body_impact(
        &mut self,
        ctx: &mut TickContext,
        area_context: &mut AreaContext,
        impact: BulletImpactData
    ) {
        self.health -= impact.damage as i32;
        
        if self.health <= 0 {
            self.mark_despawn();
        }
    }

    pub fn handle_head_impact(
        &mut self,
        ctx: &mut TickContext,
        area_context: &mut AreaContext,
        impact: BulletImpactData
    ) {
        self.health -= impact.damage as i32;

        if self.health <= 0 {

            let head_pos = area_context
                .space
                .rigid_body_set
                .get(self.head.body_handle)
                .unwrap()
                .position();

            let head_mass = area_context
                .space
                .collider_set
                .get(self.head.collider_handle)
                .unwrap()
                .mass();

            let body_part_prop = BodyPartProp::new(
                *head_pos, 
                area_context.space, 
                ctx.textures(), 
                PathBuf::from_str("assets/robo/head.png").unwrap(), 
                2, 
                head_mass, 
                2.
            );
            area_context.props.push(
                Box::new(body_part_prop)
            );
            self.mark_despawn();
        }
    }

    pub fn set_velocity(&mut self, velocity: RigidBodyVelocity<f32>, space: &mut Space) {
        space
            .rigid_body_set
            .get_mut(self.body.body_handle)
            .unwrap()
            .set_vels(velocity, true);
    }
    pub fn set_pos(&mut self, pos: Pose2, space: &mut Space) {
        space
            .rigid_body_set
            .get_mut(self.body.body_handle)
            .unwrap()
            .set_position(pos, true);
    }

    pub fn set_cursor_pos(&mut self, pos: Vec2) {
        self.cursor_pos_rapier = pos;
    }

    pub fn new(pos: Pose2, space: &mut Space, owner: Owner, textures: TextureLoader) -> Self {
        let ears = BodyPart::new(
            PathBuf::from_str("assets/robo/ears.png").unwrap(),
            2,
            100.,
            Pose2::from_translation(vec2(-100., -100.)),
            space,
            textures.clone(),
            2,
            22.,
        );

        let head = BodyPart::new(
            PathBuf::from_str("assets/robo/head.png").unwrap(),
            2,
            100.,
            pos,
            space,
            textures.clone(),
            1,
            22.,
        );

        let body = BodyPart::new(
            PathBuf::from_str("assets/newcat/body.png").unwrap(),
            2,
            1000.,
            pos,
            space,
            textures,
            2,
            22.,
        );

        // lock the rotation of the body
        space
            .rigid_body_set
            .get_mut(body.body_handle)
            .unwrap()
            .lock_rotations(true, true);

        // joint the ears to the head
        // let ear_joint = space.impulse_joint_set.insert(
        //     head.body_handle,
        //     ears.body_handle,
        //     RevoluteJointBuilder::new()
        //         .local_anchor1(vec2(0., 0.))
        //         .local_anchor2(vec2(-40., 0.))
        //         .contacts_enabled(false)
        //         .build(),
        //     true,
        // );

        // joint the head to the body
        let head_joint = space.impulse_joint_set.insert(
            body.body_handle,
            head.body_handle,
            RevoluteJointBuilder::new()
                .local_anchor1(vec2(0., 0.))
                .local_anchor2(vec2(0., -40.))
                .limits([-0.4, 0.4])
                .contacts_enabled(false)
                .build(),
            true,
        );

        let inventory = Inventory::new();
        // OTIS DEC 2025
        // pooooooooooooooooo0l0ppppppppppppppp-
        Self {
            id: PlayerId::new(),
            health: 100,
            ears,
            head,
            body,
            owner,
            previous_velocity: RigidBodyVelocity::zero(),
            ear_joint_handle: None,
            head_joint_handle: Some(head_joint),
            facing: Facing::Right,
            cursor_pos_rapier: Vec2::ZERO,
            previous_cursor_pos: Vec2::ZERO,
            max_speed: Vec2::new(350., 80.),
            selected_item: 0,
            inventory: inventory,
            last_changed_inventory_slot: web_time::Instant::now(),
            junk: Vec::new(),
            last_dash: web_time::Instant::now(),
            previous_pos: Pose2::default(),
            last_position_update: web_time::Instant::now(),
            last_autofire: web_time::Instant::now(),
            previous_selected_item: 1,
            flying: true,
            despawn: false,
            move_left_toggle: false,
            move_right_toggle: false,
            desired_camera_width: 1280.,
            current_camera_width: 1280.,
        }
    }

    pub fn change_active_inventory_slot(
        &mut self,
        ctx: &mut ClientTickContext,
        area_context: &mut AreaContext,
    ) {
        // don't interfere with camera zoom
        // this isnt the best way to do this
        if is_key_down(KeyCode::LeftControl) {
            return;
        }
        if mouse_wheel().1 == 0. {
            return;
        }

        if mouse_wheel().1 < 0. {
            if self.selected_item == 5 {
                self.selected_item = 0;

                return;
            }

            self.selected_item += 1;

            ctx.network_io
                .send_network_packet(NetworkPacket::ActiveItemSlotUpdate(ActiveItemSlotUpdate {
                    area_id: *area_context.id,
                    player_id: self.id,
                    active_item_slot: self.selected_item as u32,
                }));
        } else if mouse_wheel().1 > 0. {
            if self.selected_item == 0 {
                self.selected_item = 5;

                return;
            }

            self.selected_item -= 1;

            ctx.network_io
                .send_network_packet(NetworkPacket::ActiveItemSlotUpdate(ActiveItemSlotUpdate {
                    area_id: *area_context.id,
                    player_id: self.id,
                    active_item_slot: self.selected_item as u32,
                }));
        }
    }

    pub fn use_item(&mut self, ctx: &mut TickContext, area_context: &mut AreaContext) {
        // take the item slot out of the inventory
        let item_slot = take(&mut self.inventory.items[self.selected_item]);

        if item_slot.is_none() {
            self.inventory.items[self.selected_item] = item_slot;

            return;
        }

        let mut item_slot = item_slot.unwrap();

        let player_context = PlayerContext {
            id: &mut self.id,
            health: &mut self.health,
            ears: &mut self.ears,
            head: &mut self.head,
            body: &mut self.body,
            max_speed: &mut self.max_speed,
            owner: &mut self.owner,
            previous_velocity: &mut self.previous_velocity,
            head_joint_handle: &mut self.head_joint_handle,
            facing: &mut self.facing,
            cursor_pos_rapier: &mut self.cursor_pos_rapier,
            previous_cursor_pos: &mut self.previous_cursor_pos,
            selected_item: &mut self.selected_item,
            inventory: &mut self.inventory,
            junk: &mut self.junk,
            last_changed_inventory_slot: &mut self.last_changed_inventory_slot,
            previous_selected_item: &mut self.previous_selected_item,
            last_dash: &mut self.last_dash,
            previous_pos: &mut self.previous_pos,
            last_position_update: &mut self.last_position_update,
            last_autofire: &mut self.last_autofire,
            flying: &mut self.flying,
            despawn: &mut self.despawn,
            move_right_toggle: &mut self.move_right_toggle,
            move_left_toggle: &mut self.move_left_toggle,
            current_camera_width: &mut self.current_camera_width,
            desired_camera_width: &mut self.desired_camera_width,
        };

        if is_mouse_button_released(macroquad::input::MouseButton::Left) {
            item_slot
                .item
                .use_released(ctx, area_context, &mut player_context.into());
        } else {
            if is_mouse_button_down(macroquad::input::MouseButton::Left) {
                item_slot
                    .item
                    .use_hold(ctx, area_context, &mut player_context.into());
            }
        }

        match item_slot.quantity == 0 {
            true => {
                self.inventory.items[self.selected_item] = None;
            }
            false => self.inventory.items[self.selected_item] = Some(item_slot),
        }
    }

    pub fn update_cursor_pos(
        &mut self,
        ctx: &mut ClientTickContext,
        area_context: &mut AreaContext,
    ) {
        self.cursor_pos_rapier = rapier_mouse_world_pos(ctx.camera_rect);

        if self.cursor_pos_rapier != self.previous_cursor_pos {
            ctx.network_io
                .send_network_packet(NetworkPacket::PlayerCursorUpdate(PlayerCursorUpdate {
                    area_id: *area_context.id,
                    id: self.id,
                    pos: self.cursor_pos_rapier,
                }));
        }

        self.previous_cursor_pos = self.cursor_pos_rapier;
    }

    pub fn control_controller(
        &mut self,
        _ctx: &mut ClientTickContext,
        _area_context: &mut AreaContext,
    ) {

        // let body = space.rigid_body_set.get_mut(self.body.body_handle).unwrap();

        // if let Some(event) = ctx.gilrs.next_event() {
        //     match event.event {
        //         gilrs::EventType::ButtonPressed(button, code) => {
        //             match button {
        //                 Button::South => self.jump(body, ctx),
        //                 Button::DPadLeft => self.move_left_toggle = true,
        //                 Button::DPadRight => self.move_right_toggle = true,
        //                 _ => {}
        //             }
        //         },
        //         gilrs::EventType::ButtonReleased(button, code) => {
        //             match button {
        //                 Button::DPadLeft => self.move_left_toggle = false,
        //                 Button::DPadRight => self.move_right_toggle = false,
        //                 _ => {}
        //             }
        //         },
        //         gilrs::EventType::ButtonChanged(button, _, code) => {},
        //         gilrs::EventType::AxisChanged(axis, data, code) => {
        //             match axis {
        //                 gilrs::Axis::LeftStickX => {},
        //                 gilrs::Axis::LeftStickY => {},
        //                 gilrs::Axis::LeftZ => {},
        //                 gilrs::Axis::RightStickX => {

        //                 },
        //                 gilrs::Axis::RightStickY => {

        //                 },
        //                 gilrs::Axis::RightZ => {},
        //                 gilrs::Axis::DPadX => {},
        //                 gilrs::Axis::DPadY => {},
        //                 gilrs::Axis::Unknown => {},
        //             }
        //         },
        //         gilrs::EventType::Connected => {},
        //         gilrs::EventType::Disconnected => {},
        //         gilrs::EventType::Dropped => {},
        //         gilrs::EventType::ForceFeedbackEffectCompleted => {},
        //         _ => {},
        //     }

        // }

        // if self.move_left_toggle {
        //     self.move_left(body);
        // }

        // if self.move_right_toggle {
        //     self.move_right(body);
        // }
    }

    pub fn move_left(&mut self, _ctx: &mut ClientTickContext, area_context: &mut AreaContext) {
        let body = area_context
            .space
            .rigid_body_set
            .get_mut(self.body.body_handle)
            .unwrap();

        if body.linvel().x < -self.max_speed.x {
            return;
        }

        if body.linvel().x.is_sign_positive() {
            body.set_linvel(Vec2::new(body.linvel().x * 0.5, body.linvel().y), true);
        }

        body.set_linvel(Vec2::new(body.linvel().x - 50., body.linvel().y), true);
    }

    pub fn move_right(&mut self, _ctx: &mut ClientTickContext, area_context: &mut AreaContext) {
        let body = area_context
            .space
            .rigid_body_set
            .get_mut(self.body.body_handle)
            .unwrap();

        if body.linvel().x > self.max_speed.x {
            return;
        }

        if body.linvel().x.is_sign_negative() {
            body.set_linvel(Vec2::new(body.linvel().x * 0.5, body.linvel().y), true);
        }

        body.set_linvel(Vec2::new(body.linvel().x + 50., body.linvel().y), true);
    }

    pub fn control_mkb(&mut self, ctx: &mut ClientTickContext, area_context: &mut AreaContext) {
        if is_key_down(KeyCode::Space) {
            self.jump(ctx, area_context);
        }

        if is_key_down(KeyCode::A) {
            self.move_left(ctx, area_context);
        }
        if is_key_down(KeyCode::D) {
            self.move_right(ctx, area_context);
        }
    }

    pub fn unequip_previous_weapon(
        &mut self,
        ctx: &mut TickContext,
        area_context: &mut AreaContext,
    ) {
        if self.selected_item != self.previous_selected_item {
            // temporarily remove the item so we arent taking a borrow on inventory
            let mut item_slot = take(&mut self.inventory.items[self.previous_selected_item]);

            match item_slot {
                Some(ref mut item_slot) => {
                    let player_context = &mut PlayerContext {
                        id: &mut self.id,
                        health: &mut self.health,
                        ears: &mut self.ears,
                        head: &mut self.head,
                        body: &mut self.body,
                        max_speed: &mut self.max_speed,
                        owner: &mut self.owner,
                        previous_velocity: &mut self.previous_velocity,
                        head_joint_handle: &mut self.head_joint_handle,
                        facing: &mut self.facing,
                        cursor_pos_rapier: &mut self.cursor_pos_rapier,
                        previous_cursor_pos: &mut self.previous_cursor_pos,
                        selected_item: &mut self.selected_item,
                        inventory: &mut self.inventory,
                        junk: &mut self.junk,
                        last_changed_inventory_slot: &mut self.last_changed_inventory_slot,
                        previous_selected_item: &mut self.previous_selected_item,
                        last_dash: &mut self.last_dash,
                        previous_pos: &mut self.previous_pos,
                        last_position_update: &mut self.last_position_update,
                        last_autofire: &mut self.last_autofire,
                        flying: &mut self.flying,
                        despawn: &mut self.despawn,
                        move_right_toggle: &mut self.move_right_toggle,
                        move_left_toggle: &mut self.move_left_toggle,
                        current_camera_width: &mut self.current_camera_width,
                        desired_camera_width: &mut self.desired_camera_width,
                    };

                    item_slot.item.unequip(ctx, area_context, player_context);
                }
                None => {}
            }

            self.inventory.items[self.previous_selected_item] = item_slot;
        }
    }

    pub fn client_tick(&mut self, ctx: &mut TickContext, area_context: &mut AreaContext) {
        let current_velocity = area_context
            .space
            .rigid_body_set
            .get(self.body.body_handle)
            .unwrap()
            .vels()
            .clone();

        self.angle_weapon_to_mouse(area_context.space);
        self.angle_head_to_mouse(area_context.space);

        self.materialize_tiles(area_context.space, area_context.tiles);

        if self.owner == ctx.id() {
            self.owner_tick(ctx, area_context);
        }

        self.unequip_previous_weapon(ctx, area_context);
        self.equip_selected_item(ctx, area_context);

        self.previous_selected_item = self.selected_item;
        self.previous_velocity = current_velocity;
    }

    pub fn face_towards_mouse(
        &mut self,
        ctx: &mut ClientTickContext,
        area_context: &mut AreaContext,
    ) {
        let head_body = area_context
            .space
            .rigid_body_set
            .get_mut(self.head.body_handle)
            .unwrap();
        let angle_to_mouse = get_angle_between_rapier_points(
            head_body.position().translation,
            self.cursor_pos_rapier,
        );

        match angle_to_mouse.is_sign_positive() {
            true => self.set_facing(Facing::Right, *area_context.id, ctx),
            false => self.set_facing(Facing::Left, *area_context.id, ctx),
        }
    }
    pub fn angle_head_to_mouse(&mut self, space: &mut Space) {
        let head_joint_handle = match self.head_joint_handle {
            Some(head_joint_handle) => head_joint_handle,
            None => return,
        };

        let head_body = space.rigid_body_set.get_mut(self.head.body_handle).unwrap();
        head_body.wake_up(true);

        let angle_to_mouse = get_angle_between_rapier_points(
            head_body.position().translation,
            self.cursor_pos_rapier,
        );

        let head_joint = space
            .impulse_joint_set
            .get_mut(head_joint_handle, true)
            .unwrap();

        let target_angle = match self.facing {
            Facing::Right => -angle_to_mouse + (PI / 2.),
            Facing::Left => (angle_to_mouse + (PI / 2.)) * -1.,
        };

        if target_angle.abs() > 0.399 {
            // dont try to set the angle if we know its beyond the limit
            return;
        }

        head_joint
            .data
            .as_revolute_mut()
            .unwrap()
            .set_motor_position(target_angle, 300., 100.);
    }

    pub fn materialize_tiles(&mut self, space: &mut Space, tiles: &mut Vec<Vec<Option<Tile>>>) {
        let player_pos = space
            .rigid_body_set
            .get(self.body.body_handle)
            .unwrap()
            .position()
            .translation;

        let player_pos_tile_space = ((player_pos.x / 50.) as usize, (player_pos.y / 50.) as usize);

        // search a 10 by 10 area for blocks to materialize
        for possible_tile_x in
            (player_pos_tile_space.0.saturating_sub(5))..(player_pos_tile_space.0 + 5)
        {
            if let Some(column) = tiles.get_mut(possible_tile_x) {
                for possible_tile_y in
                    (player_pos_tile_space.1.saturating_sub(5))..(player_pos_tile_space.1 + 5)
                {
                    // check if this is a valid tile slot in the first place (might be out of bounds)
                    if let Some(tile_slot) = column.get_mut(possible_tile_y) {
                        // see if theres actually a tile
                        if let Some(tile) = tile_slot {
                            tile.materialize((possible_tile_x, possible_tile_y), space);
                        }
                    }
                }
            }
        }
    }

    pub fn draw_selected_item(&self, ctx: &mut TickContext, space: &Space) {
        match &self.inventory.items[self.selected_item] {
            Some(item_slot) => {
                item_slot.item.draw_active(ctx, space);
            }
            None => {}
        }
    }

    pub fn change_facing_direction(
        &mut self,
        ctx: &mut ClientTickContext,
        area_context: &mut AreaContext,
    ) {
        let velocity = area_context
            .space
            .rigid_body_set
            .get(self.body.body_handle)
            .unwrap()
            .linvel();

        if velocity.x > 100. {
            if !is_key_down(KeyCode::D) {
                return;
            }

            if self.facing != Facing::Right {
                self.set_facing(Facing::Right, *area_context.id, ctx);
            }
        }

        if velocity.x < -100. {
            if !is_key_down(KeyCode::A) {
                return;
            }

            if self.facing != Facing::Left {
                self.set_facing(Facing::Left, *area_context.id, ctx);
            }
        }
    }

    pub fn angle_weapon_to_mouse(&mut self, space: &mut Space) {
        match &mut self.inventory.items[self.selected_item] {
            Some(item_slot) => {
                if let Some(weapon) = item_slot.item.as_weapon_mut() {
                    angle_weapon_to_mouse(
                        space,
                        weapon,
                        self.body.body_handle,
                        self.cursor_pos_rapier,
                        self.facing,
                    );
                }
            }
            None => {}
        }
    }

    pub fn fly(&mut self, body: &mut RigidBody) {
        if is_key_down(KeyCode::Space) {
            body.set_linvel(Vec2::new(body.linvel().x, 200.), true);
        }
    }

    pub fn jump(&mut self, _ctx: &mut ClientTickContext, area_context: &mut AreaContext) {
        let body = area_context
            .space
            .rigid_body_set
            .get_mut(self.body.body_handle)
            .unwrap();

        if body.linvel().y.abs() > 1. {
            return;
        }

        body.set_linvel(Vec2::new(body.linvel().x, body.linvel().y + 700.), true);
    }

    pub fn get_selected_item_slot_mut(&mut self) -> &mut Option<ItemSlot> {
        &mut self.inventory.items[self.selected_item]
    }

    pub fn get_selected_item_mut(&mut self) -> Option<&mut dyn Item> {
        match &mut self.inventory.items[self.selected_item] {
            Some(item_slot) => Some(item_slot.item.as_mut()),
            None => None,
        }
    }

    pub fn send_position_network_update(
        &mut self,
        ctx: &mut TickContext,
        space: &mut Space,
        area_id: AreaId,
    ) {
        let pos = space
            .rigid_body_set
            .get(self.body.body_handle)
            .unwrap()
            .position();

        if (self.last_position_update.elapsed().as_secs_f32() > 3.) && *pos != self.previous_pos {
            let packet = NetworkPacket::PlayerPositionUpdate(PlayerPositionUpdate {
                area_id,
                pos: *pos,
                player_id: self.id,
            });

            ctx.send_network_packet(packet);

            self.last_position_update = web_time::Instant::now();
        }
    }

    pub fn send_velocity_network_update(
        &mut self,
        ctx: &mut TickContext,
        area_id: AreaId,
        space: &Space,
    ) {
        let current_velocity = space
            .rigid_body_set
            .get(self.body.body_handle)
            .unwrap()
            .vels();

        if self.previous_velocity != *current_velocity {
            let packet =
                crate::updates::NetworkPacket::PlayerVelocityUpdate(PlayerVelocityUpdate {
                    id: self.id.clone(),
                    area_id,
                    velocity: *current_velocity,
                });

            ctx.send_network_packet(packet);
        }
    }

    pub fn own_nearby_props(&self, area_context: &mut AreaContext, ctx: &mut TickContext) {
        let mut distances: HashMap<PropId, (PlayerId, f32)> = HashMap::new();

        for prop in &mut *area_context.props {
            let prop_body = area_context
                .space
                .rigid_body_set
                .get(prop.rigid_body_handle())
                .unwrap();
            let prop_pose = prop_body.position();
            let prop_collider = area_context
                .space
                .collider_set
                .get(prop.collider_handle())
                .unwrap();
            let prop_shape = prop_collider.shape();

            let our_player_body = area_context
                .space
                .rigid_body_set
                .get(self.body.body_handle)
                .unwrap();
            let our_player_translation = our_player_body.translation();

            let _then = web_time::Instant::now();
            let distance = prop_shape
                .distance_to_point(prop_pose, our_player_translation, true)
                .abs();

            //let distance = (prop_body.translation() - our_player_body.translation()).length();

            distances.insert(prop.id(), (self.id, distance));

            for player in &mut *area_context.players {
                let player_body = area_context
                    .space
                    .rigid_body_set
                    .get(player.body.body_handle)
                    .unwrap();

                let distance =
                    prop_shape.distance_to_point(prop_pose, player_body.translation(), true);

                if let Some((current_closest_player, current_closest_distance)) =
                    distances.get_mut(&prop.id())
                {
                    if *current_closest_distance > distance {
                        *current_closest_distance = distance;
                        *current_closest_player = player.id
                    }
                }
            }
        }

        for (prop_id, (closest_player, distance)) in distances {
            if closest_player == self.id {
                let prop = area_context
                    .props
                    .iter_mut()
                    .find(|prop| prop.id() == prop_id)
                    .unwrap();

                if prop.last_ownership_change().elapsed().as_secs() < 1 {
                    continue;
                }

                // if we are the closest but still far away we pass it to the server.
                // this might improve performance for clients?
                if distance > 300. {
                    match prop.owner().unwrap() {
                        Owner::ClientId(_) => {
                            *prop.owner_mut() = Some(Owner::Server);

                            *prop.last_ownership_change_mut() = web_time::Instant::now();

                            ctx.send_network_packet(
                                PropUpdateOwner {
                                    owner: Some(Owner::Server),
                                    id: prop_id,
                                    area_id: *area_context.id,
                                }
                                .into(),
                            );
                        }
                        Owner::Server => {
                            // already owned by the server, do nothing
                        }
                        Owner::Editor => todo!(),
                    }

                    continue;
                }

                // dont send an update if we already own the prop
                if prop.owner().unwrap() == ctx.id() {
                    continue;
                }

                *prop.owner_mut() = Some(ctx.id());

                *prop.last_ownership_change_mut() = web_time::Instant::now();

                ctx.send_network_packet(
                    PropUpdateOwner {
                        owner: Some(self.owner),
                        id: prop_id,
                        area_id: *area_context.id,
                    }
                    .into(),
                );
            }
        }
    }
    pub fn owner_tick(&mut self, ctx: &mut TickContext, area_context: &mut AreaContext) {
        if let TickContext::Client(ctx) = ctx {
            self.update_cursor_pos(ctx, area_context);
            self.change_active_inventory_slot(ctx, area_context);
            self.change_facing_direction(ctx, area_context);
            self.control_controller(ctx, area_context);
            self.control_mkb(ctx, area_context);
            self.move_camera(ctx, area_context);
            self.face_towards_mouse(ctx, area_context);
        }

        self.angle_head_to_mouse(area_context.space);
        self.own_nearby_props(area_context, ctx);
        self.use_item(ctx, area_context);
        self.send_position_network_update(ctx, area_context.space, *area_context.id);
        self.dash(area_context.space);
        self.pickup_item(
            area_context.dropped_items,
            area_context.space,
            ctx,
            *area_context.id,
        );
        self.send_velocity_network_update(ctx, *area_context.id, area_context.space);
    }

    pub fn from_save(save: PlayerSave, space: &mut Space, textures: TextureLoader) -> Self {
        let mut player = Self::new(save.pos, space, save.owner, textures.clone());

        for (index, item_slot) in save.items.iter().enumerate() {
            player.inventory.items[index] = match item_slot {
                Some(item_slot) => Some(ItemSlot::from_save(
                    item_slot.clone(),
                    space,
                    textures.clone(),
                )),
                None => None,
            }
        }

        player.id = save.id;
        player
    }

    pub fn server_tick(&mut self) {}

    pub fn save(&self, space: &Space) -> PlayerSave {
        let pos = *space
            .rigid_body_set
            .get(self.body.body_handle)
            .unwrap()
            .position();

        let mut items = Vec::new();

        for item in &self.inventory.items {
            let item_save = match item {
                Some(item) => Some(item.save(space)),
                None => None,
            };

            items.push(item_save);
        }

        PlayerSave {
            pos,
            id: self.id.clone(),
            owner: self.owner.clone(),
            items,
        }
    }

    pub fn get_pos(&self, space: &Space) -> Vec2 {
        space
            .rigid_body_set
            .get(self.body.body_handle)
            .unwrap()
            .position()
            .translation
    }

    pub fn draw_flashlight(&self, ctx: &mut TickContext, space: &Space) {
        let pos = self.get_pos(space);

    }

    pub fn draw(&mut self, ctx: &mut TickContext, space: &Space) {
        let flip_x = match self.facing {
            Facing::Right => false,
            Facing::Left => true,
        };

        self.ears.draw(ctx, space, flip_x);
        self.body.draw(ctx, space, flip_x);
        self.head.draw(ctx, space, flip_x);

        self.draw_selected_item(ctx, space);
        self.draw_inventory(ctx, space);

        let _pos = space
            .rigid_body_set
            .get(self.body.body_handle)
            .unwrap()
            .position()
            .translation;

        // draw_text(&format!("{:?}", pos), draw_context.camera_rect.x + 40., draw_context.camera_rect.y + 40., 20., WHITE);
    }
}

// #[async_trait::async_trait]
// impl Drawable for Player {
//     async fn draw(&mut self, draw_context: &DrawContext) {

//         let flip_x = match self.facing {
//             Facing::Right => false,
//             Facing::Left => true,
//         };

//         self.body.draw(draw_context.textures, draw_context.space, flip_x).await;
//         self.head.draw(draw_context.textures, draw_context.space, flip_x).await;

//         self.draw_selected_item(draw_context.space, draw_context.textures).await;
//         self.draw_inventory(draw_context.textures, draw_context.space, draw_context.prefabs, draw_context.fonts);

//         let pos = draw_context.space.rigid_body_set.get(self.body.body_handle).unwrap().position().translation;

//         draw_text(&format!("{:?}", pos), draw_context.camera_rect.x + 40., draw_context.camera_rect.y + 40., 20., WHITE);
//     }

//     fn draw_layer(&self) -> u32 {
//         1
//     }
// }

pub struct PlayerContext<'a> {
    pub id: &'a mut PlayerId,
    pub health: &'a mut i32,
    pub ears: &'a mut BodyPart,
    pub head: &'a mut BodyPart,
    pub body: &'a mut BodyPart,
    pub max_speed: &'a mut Vec2,
    pub owner: &'a mut Owner,
    pub previous_velocity: &'a mut RigidBodyVelocity<f32>,
    pub head_joint_handle: &'a mut Option<ImpulseJointHandle>,
    pub facing: &'a mut Facing,
    pub cursor_pos_rapier: &'a mut glamx::Vec2,
    pub previous_cursor_pos: &'a mut glamx::Vec2,
    pub selected_item: &'a mut usize,
    pub inventory: &'a mut Inventory,
    pub junk: &'a mut Vec<ItemSlot>, // you can hold unlimited junk
    pub last_changed_inventory_slot: &'a mut web_time::Instant,
    pub previous_selected_item: &'a mut usize,
    pub last_dash: &'a mut web_time::Instant,
    pub previous_pos: &'a mut Pose2,
    pub last_position_update: &'a mut web_time::Instant,
    pub last_autofire: &'a mut web_time::Instant,
    pub flying: &'a mut bool,
    pub despawn: &'a mut bool,
    pub move_right_toggle: &'a mut bool,
    pub move_left_toggle: &'a mut bool,
    pub current_camera_width: &'a mut f32,
    pub desired_camera_width: &'a mut f32,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct PlayerSave {
    pos: Pose2,
    owner: Owner,
    id: PlayerId, // we arent storing the player as a prefab so the player will always have an id
    items: Vec<Option<ItemSlotSave>>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct PlayerVelocityUpdate {
    pub id: PlayerId,
    pub area_id: AreaId,
    pub velocity: RigidBodyVelocity<f32>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct NewPlayer {
    pub player: PlayerSave,
    pub area_id: AreaId,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct PlayerCursorUpdate {
    pub area_id: AreaId,
    pub id: PlayerId,
    pub pos: Vec2,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct PlayerFacingUpdate {
    pub area_id: AreaId,
    pub id: PlayerId,
    pub facing: Facing,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PlayerPositionUpdate {
    pub area_id: AreaId,
    pub pos: Pose2,
    pub player_id: PlayerId,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ItemSlotQuantityUpdate {
    pub area_id: AreaId,
    pub player_id: PlayerId,
    pub inventory_index: usize,
    pub quantity: u32,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ActiveItemSlotUpdate {
    pub area_id: AreaId,
    pub player_id: PlayerId,
    pub active_item_slot: u32,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ItemSlotUpdate {
    pub area_id: AreaId,
    pub player_id: PlayerId,
    pub inventory_index: usize,
    pub item_slot: Option<ItemSlotSave>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ActiveWeaponUpdate {
    pub area_id: AreaId,
    pub player_id: PlayerId,
    pub weapon: Option<WeaponTypeSave>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PlayerHealthUpdate {
    pub area_id: AreaId,
    pub health: i32,
    pub player_id: PlayerId,
}

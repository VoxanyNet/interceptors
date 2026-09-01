use std::{fs::read_to_string, process::exit};

use glamx::Pose2;
use interceptors_lib::{
    ClientId, Config, Owner, Prefabs, ServerAssets, ServerIO, ServerTickContext, TickContext,
    area::{Area, AreaSave},
    base_prop::PropUpdateOwner,
    bullet_trail::BulletTrail,
    dissolved_pixel::DissolvedPixel,
    dropped_item::DroppedItem,
    enemy::Enemy,
    load_assets_server, load_prefabs,
    player::{ItemSlot, Player},
    updates::{LoadArea, NetworkPacket, PlayerDespawnUpdate},
    world::World,
};
use macroquad::color::WHITE;
use rapier2d::{geometry::VoxelData, prelude::SharedShape};
use tungstenite::Message;

pub struct Server {
    world: World,
    prefabs: Prefabs,
    last_tick: web_time::Instant,
    last_tick_duration: web_time::Duration,
    network_io: ServerIO,
    total_bits_sent: usize,
    previous_tick_connected_clients: Vec<ClientId>,
    assets: ServerAssets,
    config: Config,
}

impl Server {
    pub fn new() -> Self {
        let mut world = World::empty();

        let assets = load_assets_server();

        //let lobby_save: AreaSave = serde_json::from_str(&read_to_string("areas/ship.json").unwrap()).unwrap();
        let forest_save: AreaSave =
            serde_json::from_str(&read_to_string("areas/new_area.json").unwrap()).unwrap();

        let prefabs = load_prefabs();

        let forest = Area::from_save(forest_save, None, &prefabs, (&assets.textures).into());

        //forest.generate_terrain(0);

        world.areas.push(forest);

        Self {
            config: Config::default(),
            last_tick: web_time::Instant::now(),
            last_tick_duration: web_time::Duration::from_micros(1),
            network_io: ServerIO::new(),
            world,
            total_bits_sent: 0,
            previous_tick_connected_clients: Vec::new(),
            prefabs,
            assets,
        }
    }

    pub fn handle_new_client(&mut self, new_client: ClientId) {
        self.network_io.send_client(
            new_client,
            NetworkPacket::LoadArea(
                // TEMPORARILY JUST SENDING THE FIRST AREA BUT WE NEED A WAY TO DESIGNATE A SPAWN AREA
                LoadArea {
                    area: self.world.areas[0].save(),
                    id: self.world.areas[0].id,
                },
            ),
        );

        // if this is the first client we give them ownership of all the props
        if self.network_io.clients.len() == 1 {
            for area in &mut self.world.areas {
                for prop in &mut area.props {
                    *prop.owner_mut() = Some(Owner::ClientId(new_client));
                    self.network_io
                        .send_all_clients(NetworkPacket::PropUpdateOwner(PropUpdateOwner {
                            owner: Some(Owner::ClientId(new_client)),
                            id: prop.id(),
                            area_id: area.id,
                        }));
                }
            }
        }
    }

    pub fn get_connected_clients_vector(&self) -> Vec<ClientId> {
        let mut connected_clients = Vec::new();

        for client_id in self.network_io.clients.keys() {
            connected_clients.push(*client_id);
        }

        connected_clients
    }

    pub fn handle_disconnected_client(&mut self, client_id: ClientId) {
        log::info!("handling disconnect for client: {:?}", client_id);
        for area in &mut self.world.areas {
            let disconnected_player = area
                .players
                .iter_mut()
                .find(|player| player.owner == Owner::ClientId(client_id));

            if let Some(player) = disconnected_player {
                player.mark_despawn();

                self.network_io.send_all_clients(
                    PlayerDespawnUpdate {
                        area_id: area.id,
                        player_id: player.id,
                    }
                    .into(),
                );
            }

            let new_owner = area
                .players
                .iter()
                .find(|player| player.owner != Owner::ClientId(client_id))
                .map(|player| player.owner);

            area.props
                .iter_mut()
                .filter(|prop| prop.owner() == Some(Owner::ClientId(client_id)))
                .for_each(|prop| {
                    *prop.owner_mut() = new_owner;

                    self.network_io.send_all_except(
                        PropUpdateOwner {
                            owner: prop.owner(),
                            id: prop.id(),
                            area_id: area.id,
                        }
                        .into(),
                        client_id,
                    );
                });
        }

        // if self.network_io.clients.keys().len() == 0 {

        //     let lobby: AreaSave = serde_json::from_str(&read_to_string("areas/newoffice.json").unwrap()).unwrap();
        //     self.world.areas[0] = Area::from_save(lobby, Some(AreaId::new()), &self.prefabs, (&self.assets.textures).into());
        //     self.world.areas[0].generate_terrain(0);
        // }
    }

    pub fn run(&mut self) {
        loop {
            let mut disconnected_clients = Vec::new();

            for client_id in &self.previous_tick_connected_clients {
                if !self.get_connected_clients_vector().contains(&client_id) {
                    disconnected_clients.push(client_id.clone());
                }
            }

            for client in disconnected_clients {
                self.handle_disconnected_client(client);
            }

            self.previous_tick_connected_clients = self.get_connected_clients_vector();

            // only tick every 8 ms
            if self.last_tick.elapsed().as_millis() > 8 {
                self.tick();
            }

            let new_client = self.network_io.accept_new_client();

            if let Some(new_client) = new_client {
                self.handle_new_client(new_client);
            }

            let packets = self.receive_packets();
            self.handle_packets(packets);

            self.network_io.flush(&mut self.total_bits_sent);
        }
    }

    pub fn handle_packets(&mut self, network_packets: Vec<(ClientId, NetworkPacket)>) {
        for (client_id, network_packet) in network_packets {
            match &network_packet {
                NetworkPacket::UpdatePropVoxels(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();
                    let prop = area
                        .props
                        .iter_mut()
                        .find(|prop| prop.id() == update.prop_id);

                    let Some(prop) = prop else {
                        continue;
                    };

                    let collider = area
                        .space
                        .collider_set
                        .get_mut(prop.collider_handle())
                        .unwrap();

                    let cos = collider.rotation().cos();
                    let sin = collider.rotation().sin();

                    let body = area
                        .space
                        .rigid_body_set
                        .get(prop.rigid_body_handle())
                        .unwrap();

                    let body_rotation = body.rotation().clone();
                    let body_vels = body.vels().clone();

                    let voxel_collider = collider.shape().as_voxels().unwrap();

                    let current_voxels: Vec<VoxelData> = voxel_collider
                        .voxels()
                        .filter(|x| !x.state.is_empty())
                        .collect();

                    let removed_voxels_positions: Vec<glamx::Vec2> = current_voxels
                        .iter()
                        .filter(|voxel| !update.new_voxels.contains(&voxel.grid_coords))
                        .map(|voxel| {
                            let rotated_x = voxel.center.x * cos - voxel.center.y * sin;
                            let rotated_y = voxel.center.x * sin + voxel.center.y * cos;

                            let world_x = rotated_x + collider.translation().x;
                            let world_y = rotated_y + collider.translation().y;

                            glamx::Vec2::new(world_x, world_y)
                        })
                        .collect();

                    collider
                        .set_shape(SharedShape::voxels(glamx::vec2(8., 8.), &update.new_voxels));

                    for removed_voxel in removed_voxels_positions {
                        if area.dissolved_pixels.len() >= self.config.max_dissolved_pixels {
                            break;
                        }

                        area.dissolved_pixels.push(DissolvedPixel::new(
                            Pose2::new(removed_voxel, body_rotation.angle()),
                            &mut area.space,
                            WHITE,
                            8.,
                            Some(10.),
                            Some(body_vels),
                        ));
                    }

                    *prop.removed_voxels_mut() = update.removed_voxels.clone();
                    *prop.voxels_modified_mut() = true;

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::SetPropVoxel(_update) => {
                    panic!();
                    // just forward it for now
                    // self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::MasterUpdate(_update) => {
                    panic!("received client bound update");
                }
                NetworkPacket::Ping(_ping) => {
                    self.network_io
                        .send_client(client_id, network_packet.clone());
                }
                NetworkPacket::PropVelocityUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let prop = area.props.iter_mut().find(|prop| prop.id() == update.id);

                    // if prop.is_none() {
                    //     if let Some(computer) = &mut area.computer {
                    //         if computer.prop.id == update.id {
                    //             prop = Some(&mut computer.prop);
                    //         }
                    //     }
                    // }

                    if let Some(prop) = prop {
                        let body = area
                            .space
                            .rigid_body_set
                            .get_mut(prop.rigid_body_handle())
                            .unwrap();

                        body.set_vels(update.velocity, true);

                        self.network_io.send_all_except(network_packet, client_id);
                    }
                }
                NetworkPacket::NewProp(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    area.props.push(
                        update
                            .prop
                            .load(&mut area.space, (&self.assets.textures).into()),
                    );

                    self.network_io.send_all_except(network_packet, client_id);
                }

                NetworkPacket::NewDroppedItemUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    area.dropped_items.push(DroppedItem::from_save(
                        update.dropped_item.clone(),
                        &mut area.space,
                        &self.prefabs,
                        (&self.assets.textures).into(),
                    ));

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::RemoveDroppedItemUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let dropped_item = area
                        .dropped_items
                        .iter_mut()
                        .find(|dropped_item| dropped_item.id == update.dropped_item_id)
                        .unwrap();

                    dropped_item.mark_despawn();

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::NewPlayer(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    area.players.push(Player::from_save(
                        update.player.clone(),
                        &mut area.space,
                        (&self.assets.textures).into(),
                    ));

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::PlayerVelocityUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let player = area
                        .players
                        .iter_mut()
                        .find(|player| player.id == update.id)
                        .unwrap();

                    player.set_velocity(update.velocity, &mut area.space);

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::PlayerHealthUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let player = area
                        .players
                        .iter_mut()
                        .find(|player| player.id == update.player_id)
                        .unwrap();

                    player.health = update.health;

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::DroppedItemVelocityUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let dropped_item = area
                        .dropped_items
                        .iter_mut()
                        .find(|dropped_item| dropped_item.id == update.id)
                        .unwrap();

                    dropped_item.set_velocity(&mut area.space, update.velocity);

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::PlayerCursorUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let player = area
                        .players
                        .iter_mut()
                        .find(|player| player.id == update.id)
                        .unwrap();

                    player.set_cursor_pos(update.pos);

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::PlayerFacingUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let player = area
                        .players
                        .iter_mut()
                        .find(|player| player.id == update.id)
                        .unwrap();

                    player.facing = update.facing;

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::SpawnBulletTrail(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    area.bullet_trails.push(BulletTrail::from_save(update.save));

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::PlayerPositionUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let player = area
                        .players
                        .iter_mut()
                        .find(|player| player.id == update.player_id)
                        .unwrap();

                    let _current_pos = area
                        .space
                        .rigid_body_set
                        .get(player.body.body_handle)
                        .unwrap()
                        .position();

                    player.set_pos(update.pos, &mut area.space);

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::PropPositionUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let prop = match area
                        .props
                        .iter_mut()
                        .find(|prop| { prop.id() } == update.prop_id)
                    {
                        Some(prop) => prop,
                        None => {
                            log::warn!("Received bad prop position update");

                            continue;
                        }
                    };

                    prop.set_pos(update.pos, &mut area.space);

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::LoadArea(_update) => {
                    panic!("server received client bound load area update");
                }
                NetworkPacket::PropUpdateOwner(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let Some(prop) = area
                        .props
                        .iter_mut()
                        .find(|prop| { prop.id() } == update.id)
                    else {
                        log::warn!("client: {:?} sent an invalid prop update", client_id);
                        return;
                    };

                    *prop.last_ownership_change_mut() = web_time::Instant::now();

                    *prop.owner_mut() = update.owner;

                    self.network_io.send_all_except(network_packet, client_id);
                }

                NetworkPacket::DissolveProp(_update) => {
                    // we can just pass this along to the other clients because the server doesnt really care about the physics of the dissolved props :)))

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::RemovePropUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    if let Some(prop) = area
                        .props
                        .iter_mut()
                        .find(|prop| prop.id() == update.prop_id)
                    {
                        prop.mark_despawn();
                    }

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::ActiveItemSlotUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let player = area
                        .players
                        .iter_mut()
                        .find(|player| player.id == update.player_id)
                        .unwrap();

                    player.selected_item = update.active_item_slot as usize;

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::ItemSlotQuantityUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let player = area
                        .players
                        .iter_mut()
                        .find(|player| player.id == update.player_id)
                        .unwrap();

                    match &mut player.inventory.items[update.inventory_index] {
                        Some(item_slot) => {
                            item_slot.quantity = update.quantity;
                        }
                        None => {
                            log::warn!("Received quantity update for invalid item index");

                            continue;
                        }
                    }

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::ItemSlotUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let player = area
                        .players
                        .iter_mut()
                        .find(|player| player.id == update.player_id)
                        .unwrap();

                    player.inventory.items[update.inventory_index] = match &update.item_slot {
                        Some(item_slot_save) => Some(ItemSlot::from_save(
                            item_slot_save.clone(),
                            &mut area.space,
                            (&self.assets.textures).into(),
                        )),
                        None => None,
                    };

                    self.network_io.send_all_except(network_packet, client_id);
                }

                NetworkPacket::NewEnemyUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let enemy = Enemy::from_save(
                        update.enemy.clone(),
                        &mut area.space,
                        (&self.assets.textures).into(),
                    );
                    area.enemies.push(enemy);

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::EnemyPositionUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let enemy = area
                        .enemies
                        .iter()
                        .find(|enemy| enemy.id == update.enemy_id)
                        .unwrap();

                    area.space
                        .rigid_body_set
                        .get_mut(enemy.body.body_handle)
                        .unwrap()
                        .set_position(update.position, true);

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::EnemyVelocityUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let enemy = area
                        .enemies
                        .iter()
                        .find(|enemy| enemy.id == update.enemy_id)
                        .unwrap();

                    area.space
                        .rigid_body_set
                        .get_mut(enemy.body.body_handle)
                        .unwrap()
                        .set_vels(update.velocity, true);

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::EnemyWeaponUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let enemy = area
                        .enemies
                        .iter_mut()
                        .find(|enemy| enemy.id == update.enemy_id)
                        .unwrap();

                    enemy.item = Some(update.item.load());

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::EnemyHealthUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    if let Some(enemy) = area
                        .enemies
                        .iter_mut()
                        .find(|enemy| enemy.id == update.enemy_id)
                    {
                        enemy.health = update.health;
                    }

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::EnemyDespawnUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let enemy = area
                        .enemies
                        .iter_mut()
                        .find(|enemy| enemy.id == update.enemy_id)
                        .unwrap();

                    enemy.mark_despawn();

                    self.network_io.send_all_except(network_packet, client_id);
                }

                NetworkPacket::PlayerDespawnUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();
                    let player = area
                        .players
                        .iter_mut()
                        .find(|player| player.id == update.player_id)
                        .unwrap();

                    player.mark_despawn();

                    self.network_io.send_all_except(network_packet, client_id);
                }
                NetworkPacket::StupidDissolvedPixelVelocityUpdate(_update) => {
                    // server doesnt care about this!
                    self.network_io.send_all_except(network_packet, client_id);
                }
            }
        }
    }

    pub fn receive_packets(&mut self) -> Vec<(ClientId, NetworkPacket)> {
        // we should really just return HashMap<ClientId, Vec<NetworkPacket>> but i dont feel like rewriting the handle packets function

        let mut disconnected_clients: Vec<ClientId> = Vec::default();
        let mut packets: Vec<(ClientId, NetworkPacket)> = Vec::new();

        'client_loop: for (client_id, client) in &mut self.network_io.clients {
            loop {
                let update_bytes = match client.read() {
                    Ok(message) => match message {
                        Message::Binary(update_bytes) => update_bytes,
                        Message::Close(_close_message) => {
                            log::info!("Client {:?} disconnected", client_id);
                            disconnected_clients.push(*client_id);
                            continue 'client_loop;
                        }
                        _ => {
                            log::warn!(
                                "Client {:?} tried to send non binary message. Disconnecting them.",
                                client_id
                            );
                            disconnected_clients.push(*client_id);
                            continue 'client_loop;
                        }
                    },
                    Err(error) => {
                        match error {
                            tungstenite::Error::Io(io_error) => {
                                match io_error.kind() {
                                    std::io::ErrorKind::WouldBlock => {
                                        // this means that there was no update to read

                                        continue 'client_loop; // move to the next client
                                    }
                                    std::io::ErrorKind::ConnectionReset => {
                                        log::info!("Client {:?} disconnected", client_id);
                                        disconnected_clients.push(*client_id);
                                        continue 'client_loop;
                                    }
                                    _ => {
                                        log::error!("Unhandled io error: {}", io_error);
                                        exit(1);
                                    }
                                }
                            }

                            tungstenite::Error::Protocol(error) => {
                                log::info!(
                                    "Client {:?} disconnected due to a protocol error: {:?}",
                                    client_id,
                                    error
                                );
                                disconnected_clients.push(*client_id);
                                continue 'client_loop;
                            }

                            _ => {
                                log::error!(
                                    "Unhandled websocket message read error: {}",
                                    error.to_string()
                                );
                                exit(1);
                            }
                        }
                    }
                };

                let update_json = String::from_utf8(update_bytes).unwrap();

                let client_packets: Vec<NetworkPacket> =
                    serde_json::from_str(&update_json).unwrap();

                // we should really just return HashMap<ClientId, Vec<NetworkPacket>>
                for packet in client_packets {
                    packets.push((*client_id, packet));
                }
            }
        }

        for disconnected_client in disconnected_clients {
            self.network_io.clients.remove(&disconnected_client);
        }
        packets
    }

    pub fn tick(&mut self) {
        let _megabits = self.total_bits_sent as f32 / 1000000 as f32;

        let ctx = ServerTickContext {
            config: &mut self.config,
            network_io: &mut self.network_io,
            last_tick_duration: self.last_tick_duration,
        };

        self.world.tick(&mut TickContext::Server(ctx));

        self.last_tick_duration = self.last_tick.elapsed();
        self.last_tick = web_time::Instant::now();
    }
}

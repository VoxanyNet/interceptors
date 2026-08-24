use std::{collections::HashMap, process::exit};

use glamx::Pose2;
use interceptors_lib::{
    Assets, ClientIO, ClientId, ClientTickContext, Config, DrawCommands, NormalsCommands, Owner,
    Prefabs, TickContext,
    area::Area,
    bullet_trail::BulletTrail,
    button::Button,
    dissolved_pixel::DissolvedPixel,
    dropped_item::DroppedItem,
    enemy::Enemy,
    font_loader::FontLoader,
    get_intersections,
    material_loader::MaterialLoader,
    player::{ItemSlot, Player},
    screen_shake::ScreenShakeParameters,
    sound_loader::SoundLoader,
    texture_loader::ClientTextureLoader,
    updates::{NetworkPacket, Ping},
    world::World,
};
use macroquad::{
    camera::{Camera2D, set_camera, set_default_camera}, color::{BLACK, WHITE}, input::{KeyCode, is_key_down, is_key_released, is_mouse_button_released, mouse_position, show_mouse}, material::{MaterialParams, gl_use_material}, math::{Rect, vec2, vec3, vec4}, miniquad::{BlendState, PipelineParams, UniformDesc, UniformType}, prelude::{Material, ShaderSource, gl_use_default_material, load_material}, telemetry::{self, DrawCallTelemetry, capture_frame, resume_gl_capture}, text::draw_text, texture::{
        DrawTextureParams, FilterMode::Nearest, RenderTarget, build_textures_atlas, draw_texture_ex, render_target, render_target_ex,
    }, time::draw_fps, window::{clear_background, get_internal_gl, next_frame, screen_height, screen_width},
};
use rapier2d::{geometry::VoxelData, math::Vector, prelude::SharedShape};

use crate::shaders::{CRT_FRAGMENT_SHADER, CRT_VERTEX_SHADER};

const NORMAL_MAP_FRAGMENT_SHADER: &'static str = "#version 100

precision lowp float;

//attributes from vertex shader
varying vec4 vColor;
varying vec2 vTexCoord;

//our texture samplers
uniform sampler2D Texture;   //diffuse map
uniform sampler2D u_normals;   //normal map

//values used for shading algorithm...
uniform vec2 Resolution;      //resolution of screen
uniform vec3 LightPos;        //light position, normalized
uniform vec4 LightColor;      //light RGBA -- alpha is intensity
uniform vec4 AmbientColor;    //ambient RGBA -- alpha is intensity 
uniform vec3 Falloff;         //attenuation coefficients
uniform float Radius; 

void main() {
	//RGBA of our diffuse color
	vec4 DiffuseColor = texture2D(Texture, vTexCoord);

    // if (DiffuseColor.a < 1.) {
    //     discard;

    //     return;
    // }
	
	//RGB of our normal map
	vec3 NormalMap = texture2D(u_normals, vTexCoord).rgb;
	
	//The delta position of light
	vec3 LightDir = vec3(LightPos.xy - (gl_FragCoord.xy / Resolution.xy), LightPos.z);
	
	//Correct for aspect ratio
	LightDir.x *= Resolution.x / Resolution.y;
	
	//Determine distance (used for attenuation) BEFORE we normalize our LightDir
	float D = length(LightDir);
	
	//normalize our vectors
	vec3 N = normalize(NormalMap * 2.0 - 1.0);
    N.g *= -1.0;

	vec3 L = normalize(LightDir);
	
	//Pre-multiply light color with intensity
	//Then perform N dot L to determine our diffuse term
	vec3 Diffuse = (LightColor.rgb * LightColor.a) * max(dot(N, L), 0.0);

	//pre-multiply ambient color with intensity
	vec3 Ambient = AmbientColor.rgb * AmbientColor.a;
	
	//calculate attenuation
    // CHANGED
    float Attenuation = clamp(1.0 - D*D /(Radius * Radius), 0.0, 1.0);
    Attenuation *= Attenuation;
	//float Attenuation = 1.0 / ( Falloff.x + (Falloff.y*D) + (Falloff.z*D*D) );
	
	//the calculation which brings it all together
    // CHANGED
	vec3 Intensity = Ambient + Diffuse * Attenuation;
    //vec3 Intensity = Diffuse * Attenuation;
	vec3 FinalColor = DiffuseColor.rgb * Intensity;
    
	gl_FragColor = vColor * vec4(FinalColor, DiffuseColor.a);
}
";

const DEFAULT_VERTEX_SHADER: &'static str = "#version 100
precision highp float;

attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;

varying vec2 uv;
varying vec4 vColor;
varying vec2 vTexCoord;

uniform mat4 Model;
uniform mat4 Projection;

void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    vColor = color0;
    uv = texcoord;
    vTexCoord = texcoord;
}
";

pub struct Client {
    lighting_material: Material,
    graphics_config: Config,
    packets_sent: i32,
    last_network_flush: web_time::Instant,
    network_io: ClientIO,
    pings: HashMap<u64, web_time::Instant>,
    world: World,
    client_id: ClientId,
    camera_rect: Rect,
    textures: ClientTextureLoader,
    last_tick_duration: web_time::Duration,
    last_tick: web_time::Instant,
    latency: web_time::Duration,
    last_ping_sample: web_time::Instant,
    prefab_data: Prefabs,
    material: Material,
    render_target: RenderTarget,
    // each light layer gets a render target for its normals
    normals_render_target: RenderTarget,
    screen_shake: ScreenShakeParameters,
    start: web_time::Instant,
    sounds: SoundLoader,
    camera: Camera2D,
    spawned: bool,
    fonts: FontLoader,
    test_button: Button,
    material_loader: MaterialLoader,
    draw_commands: DrawCommands,
    normal_map_draw_commands: NormalsCommands,
    debug_strings: Vec<String>,
    last_tick_resolution: (f32, f32),
    resolution_changed: bool,
}

impl Client {
    pub async fn connect(assets: Assets) -> Self {

        let lighting_material = load_material(
            ShaderSource::Glsl { 
                vertex: DEFAULT_VERTEX_SHADER, 
                fragment: NORMAL_MAP_FRAGMENT_SHADER 
            }, 
            MaterialParams {  
                uniforms: vec![
                    UniformDesc::new("Resolution", UniformType::Float2),
                    UniformDesc::new("LightPos", UniformType::Float3),
                    UniformDesc::new("LightColor", UniformType::Float4),
                    UniformDesc::new("AmbientColor", UniformType::Float4),
                    UniformDesc::new("Falloff", UniformType::Float3),
                    UniformDesc::new("Angle", UniformType::Float1),
                    UniformDesc::new("Radius", UniformType::Float1),
                    UniformDesc::new("Ambient", UniformType::Int1) // there is no bool uniform in macroquad
                ],
                textures: vec![
                    "u_normals".to_string()
                ],
                //..Default::default()
                pipeline_params: PipelineParams {
                    color_blend: Some(
                        BlendState::new(
                            macroquad::miniquad::Equation::Add, 
                            macroquad::miniquad::BlendFactor::One, 
                            macroquad::miniquad::BlendFactor::One
                        )
                    ),
                    depth_test: macroquad::miniquad::Comparison::LessOrEqual,
                    ..Default::default()
                },
                
            }
        ).unwrap();
        show_mouse(true);

        let url = "ws://127.0.0.1:5560";

        #[cfg(target_arch = "wasm32")]
        let url = "wss://interceptors.voxany.net/ws/";

        #[cfg(feature = "discord")]
        let url = format!("wss://{}.discordsays.com/ws/", client_id);

        let (mut server_send, server_receive) =
            match ewebsock::connect(url, ewebsock::Options::default()) {
                Ok(result) => result,
                Err(error) => {
                    panic!("failed to connect to server: {}", error)
                }
            };

        // wait for Opened event from server
        loop {
            match server_receive.try_recv() {
                Some(event) => match event {
                    ewebsock::WsEvent::Opened => {
                        log::info!("Received opened message from server");
                        break;
                    }
                    ewebsock::WsEvent::Message(message) => match message {
                        _ => {
                            log::error!("Received a message from the server");
                            exit(1);
                        }
                    },
                    ewebsock::WsEvent::Error(error) => {
                        log::error!("Received error when trying to connect to server: {}", error);
                        exit(1);
                    }
                    ewebsock::WsEvent::Closed => {
                        log::error!("Server closed when trying to connect");
                        exit(1);
                    }
                },
                None => {
                    macroquad::window::next_frame().await; // let js runtime main thread continue execution while we wait

                    continue;
                }
            }
        }

        let client_id = ClientId::new();

        server_send.send(ewebsock::WsMessage::Binary(
            serde_json::to_string(&client_id)
                .unwrap()
                .as_bytes()
                .to_vec(),
        ));

        let world_render_target = render_target(screen_width() as u32, screen_height() as u32);
        world_render_target
            .texture
            .set_filter(Nearest);

        let normals_render_target = render_target(screen_width() as u32, screen_height() as u32);
        normals_render_target.texture.set_filter(Nearest);

        let material = load_material(
            ShaderSource::Glsl {
                vertex: CRT_VERTEX_SHADER,
                fragment: CRT_FRAGMENT_SHADER,
            },
            Default::default(),
        )
        .unwrap();

        let server = ClientIO {
            send: server_send,
            receive: server_receive,
            packet_queue: Vec::new(),
        };

        // create world camera
        let camera_rect = Rect {
            x: 0.,
            y: 0.,
            w: 1280.,
            h: 720.,
        };

        let mut camera = Camera2D::from_display_rect(camera_rect);
        camera.render_target = Some(world_render_target.clone());

        camera.zoom.y = -camera.zoom.y;

        set_camera(&camera);

        let test_button = Button::new(
            Rect {
                x: 0.,
                y: 0.,
                w: 100.,
                h: 100.,
            },
            None,
        );

        log::debug!("Connected to server!");
        log::debug!("Among us in real life");
        Self {
            
            graphics_config: Config::default(),
            normal_map_draw_commands: NormalsCommands::new(),
            debug_strings: Vec::new(),
            draw_commands: DrawCommands::new(),
            packets_sent: 0,
            network_io: server,
            pings: HashMap::new(),
            world: World::empty(),
            client_id,
            camera_rect,
            normals_render_target,
            textures: assets.textures,
            last_tick: web_time::Instant::now(),
            last_tick_duration: web_time::Duration::from_millis(1),
            latency: web_time::Duration::from_millis(1),
            last_ping_sample: web_time::Instant::now(),
            prefab_data: assets.prefabs,
            material,
            render_target: world_render_target,
            screen_shake: ScreenShakeParameters::default(None, None),
            start: web_time::Instant::now(),
            sounds: assets.sounds,
            spawned: false,
            camera,
            fonts: assets.fonts,
            test_button,
            material_loader: assets.material_loader,
            last_network_flush: web_time::Instant::now(),
            last_tick_resolution: (screen_width(), screen_height()),
            resolution_changed: false,
            lighting_material,
        }
    }
}

impl Client {
    pub async fn run(&mut self) {
        macroquad::telemetry::enable();

        log::debug!("{:?}", telemetry::gpu_queries());

        loop {

            if is_key_released(KeyCode::T) {
                log::debug!("building texture atlas");
                build_textures_atlas();
            }
            self.tick();
            self.receive_and_handle_packets();

            let then = web_time::Instant::now();
            self.draw().await;
            self.debug_strings
                .push(format!("Total draw time: {:?}", then.elapsed()));
        }
    }

    pub fn receive_and_handle_packets(&mut self) {
        let packets = self.network_io.receive_packets();
        self.handle_packets(packets);
    }

    pub fn measure_latency(&mut self) {
        let ping = Ping::new();
        // sample ping every second
        if self.last_ping_sample.elapsed().as_secs_f32() > 1. {
            self.network_io
                .send_network_packet(NetworkPacket::Ping(ping));
        };

        self.pings.insert(ping.id.clone(), web_time::Instant::now());
    }

    pub fn handle_packets(&mut self, packets: Vec<NetworkPacket>) {
        for packet in packets {
            match packet {
                NetworkPacket::SetPropVoxel(update) => {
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

                    let voxels = area
                        .space
                        .collider_set
                        .get_mut(prop.collider_handle())
                        .unwrap()
                        .shape_mut()
                        .as_voxels_mut()
                        .unwrap();

                    let new_voxels: Vec<glamx::IVec2> = voxels
                        .voxels()
                        .filter(|voxel| voxel.grid_coords != update.voxel_index)
                        .map(|voxel| voxel.grid_coords)
                        .collect();

                    area.space
                        .collider_set
                        .get_mut(prop.collider_handle())
                        .unwrap()
                        .set_shape(SharedShape::voxels(glamx::vec2(8., 8.), &new_voxels));

                    prop.removed_voxels_mut().push(update.voxel_index);
                }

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
                        if area.dissolved_pixels.len() >= self.graphics_config.max_dissolved_pixels
                        {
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

                    *prop.removed_voxels_mut() = update.removed_voxels;
                    *prop.voxels_modified_mut() = true;
                }

                NetworkPacket::MasterUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    area.master = Some(update.master.clone());
                }

                NetworkPacket::Ping(ping) => {
                    self.latency = self.pings.remove(&ping.id).unwrap().elapsed();
                }
                NetworkPacket::LoadArea(load_area) => {
                    self.world.areas.push(Area::from_save(
                        load_area.area,
                        Some(load_area.id),
                        &self.prefab_data,
                        (&self.textures).into(),
                    ));
                }

                NetworkPacket::PropVelocityUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let prop = area.props.iter_mut().find(|prop| prop.id() == update.id);

                    if let Some(prop) = prop {
                        if prop.should_despawn() {
                            continue;
                        }

                        let body = area
                            .space
                            .rigid_body_set
                            .get_mut(prop.rigid_body_handle())
                            .unwrap();

                        body.set_vels(update.velocity, true);
                    }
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
                        continue;
                    };

                    *prop.last_ownership_change_mut() = web_time::Instant::now();

                    *prop.owner_mut() = update.owner;
                }
                NetworkPacket::NewProp(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    area.props
                        .push(update.prop.load(&mut area.space, (&self.textures).into()));
                }
                NetworkPacket::NewPlayer(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    area.players.push(Player::from_save(
                        update.player,
                        &mut area.space,
                        (&self.textures).into(),
                    ));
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

                    let player_body = area
                        .space
                        .rigid_body_set
                        .get(player.body.body_handle)
                        .unwrap();

                    let _player_pos = player_body.position();

                    player.set_velocity(update.velocity, &mut area.space);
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
                }
                NetworkPacket::SpawnBulletTrail(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    area.bullet_trails.push(BulletTrail::from_save(update.save));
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
                    player.set_pos(update.pos, &mut area.space);
                }
                NetworkPacket::PropPositionUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let prop = if let Some(prop) = area
                        .props
                        .iter_mut()
                        .find(|prop| { prop.id() } == update.prop_id)
                    {
                        prop
                    } else {
                        continue;
                    };

                    // we might receive old position updates from preview owners and we are just going to ignore those :)
                    if prop.owner() == Some(Owner::ClientId(self.client_id)) {
                        continue;
                    }

                    prop.set_pos(update.pos, &mut area.space);
                    *prop.last_received_position_update_mut() = web_time::Instant::now();
                }
                NetworkPacket::DissolveProp(_update) => {

                    // let area = self.world.areas.iter_mut().find(|area| {area.id == update.area_id}).unwrap();

                    // let prop = area.props.iter_mut().find(|prop|{prop.id() == update.prop_id}).unwrap();

                    // prop.dissolve(&self.textures, &mut area.space, &mut area.dissolved_pixels,None, area.id);
                }
                NetworkPacket::RemovePropUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let prop = area
                        .props
                        .iter_mut()
                        .find(|prop| prop.id() == update.prop_id)
                        .unwrap();

                    prop.mark_despawn();
                }
                NetworkPacket::NewDroppedItemUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    area.dropped_items.push(DroppedItem::from_save(
                        update.dropped_item,
                        &mut area.space,
                        &self.prefab_data,
                        (&self.textures).into(),
                    ));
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

                    player.inventory.items[update.inventory_index] = match update.item_slot {
                        Some(item_slot_save) => Some(ItemSlot::from_save(
                            item_slot_save,
                            &mut area.space,
                            (&self.textures).into(),
                        )),
                        None => None,
                    }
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
                        .iter_mut()
                        .find(|enemy| enemy.id == update.enemy_id)
                        .unwrap();

                    area.space
                        .rigid_body_set
                        .get_mut(enemy.body.body_handle)
                        .unwrap()
                        .set_position(update.position, true);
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
                        .iter_mut()
                        .find(|enemy| enemy.id == update.enemy_id)
                        .unwrap();

                    area.space
                        .rigid_body_set
                        .get_mut(enemy.body.body_handle)
                        .unwrap()
                        .set_vels(update.velocity, true);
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
                }
                NetworkPacket::NewEnemyUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let enemy =
                        Enemy::from_save(update.enemy, &mut area.space, (&self.textures).into());

                    area.enemies.push(enemy);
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
                        enemy.last_health_update = web_time::Instant::now();
                        enemy.health = update.health
                    }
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

                    player.health = update.health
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
                }
                NetworkPacket::StupidDissolvedPixelVelocityUpdate(update) => {
                    let area = self
                        .world
                        .areas
                        .iter_mut()
                        .find(|area| area.id == update.area_id)
                        .unwrap();

                    let intersections = get_intersections(
                        update.weapon_pos,
                        &mut area.space,
                        update.bullet_vector,
                        None,
                    );

                    for dissolved_pixel in &mut area.dissolved_pixels {
                        let collider = dissolved_pixel.collider;

                        for impact in intersections
                            .iter()
                            .filter(|impact| impact.intersected_collider == collider)
                        {
                            let body = area
                                .space
                                .rigid_body_set
                                .get_mut(dissolved_pixel.body)
                                .unwrap();
                            body.apply_impulse(
                                Vector::new(
                                    impact.intersection_vector.x * 5000.,
                                    impact.intersection_vector.y * 5000.,
                                ),
                                true,
                            );
                        }
                    }
                }
            }
        }
    }

    pub fn ping(&mut self) {
        if is_key_released(KeyCode::E) {
            let ping = Ping::new();

            self.pings.insert(ping.id, web_time::Instant::now());

            self.network_io
                .send_network_packet(NetworkPacket::Ping(ping));
        }
    }

    pub fn update_camera_to_match_screen_size(&mut self) {
        self.camera_rect.w = screen_width();
        self.camera_rect.h = screen_height();
    }

    fn update_world_render_target(&mut self) {
        let new_render_target = render_target(screen_width() as u32, screen_height() as u32);
        new_render_target
            .texture
            .set_filter(macroquad::texture::FilterMode::Nearest);

        self.render_target = new_render_target.clone();
        self.camera.render_target = Some(new_render_target);
    }

    fn update_normals_render_target(&mut self) {

        let new_render_target = render_target(screen_width() as u32, screen_height() as u32);
        
        new_render_target
            .texture
            .set_filter(macroquad::texture::FilterMode::Nearest);

        self.normals_render_target = new_render_target;
    
    }

    fn update_render_targets_to_match_screen_resolution(&mut self) {
        if self.resolution_changed {
            self.update_world_render_target();
            self.update_normals_render_target();
        }
    }

    fn check_for_resolution_change(&mut self) {
        let current_tick_resolution = (screen_width(), screen_height());

        if self.last_tick_resolution != current_tick_resolution {
            self.resolution_changed = true;
        } else {
            self.resolution_changed = false;
        }

        self.last_tick_resolution = current_tick_resolution;
    }

    pub fn tick(&mut self) {
        self.check_for_resolution_change();
        self.update_render_targets_to_match_screen_resolution();
        self.measure_latency();
        self.ping();

        let ctx = ClientTickContext {
            normal_map_draw_commands: &mut self.normal_map_draw_commands,
            start: &self.start,
            draw_commands: &mut self.draw_commands,
            material_loader: &mut self.material_loader,
            network_io: &mut self.network_io,
            last_tick_duration: &self.last_tick_duration,
            client_id: &self.client_id,
            camera_rect: &mut self.camera_rect,
            prefabs: &self.prefab_data,
            screen_shake: &mut self.screen_shake,
            sounds: &mut self.sounds,
            textures: &self.textures,
            camera: &self.camera,
            fonts: &self.fonts,
            debug_strings: &mut self.debug_strings,
            graphics_config: &mut self.graphics_config,
        };

        self.world.tick(&mut TickContext::Client(ctx));

        self.flush_network_io();
        self.update_last_tick_duration();
    }

    fn update_last_tick_duration(&mut self) {
        self.last_tick_duration = self.last_tick.elapsed();
        self.last_tick = web_time::Instant::now();
    }

    fn flush_network_io(&mut self) {
        if self.last_network_flush.elapsed().as_millis() >= 33 {
            self.network_io.flush();
            self.packets_sent += 1;
            self.last_network_flush = web_time::Instant::now();
        }
    }

    pub fn calculate_shaken_camera_rect(&self) -> Rect {
        let elapsed = self.start.elapsed().as_secs_f64();

        let x_shake = {
            let frequency_modifier = self.screen_shake.x_frequency;

            let magnitude_modifier = self.screen_shake.x_intensity;

            let offset = self.screen_shake.x_offset;

            magnitude_modifier * ((frequency_modifier * elapsed) + offset).sin()
        };

        let y_shake = {
            let frequency_modifier = self.screen_shake.y_frequency;

            let magnitude_modifier = self.screen_shake.y_intensity;

            let offset = self.screen_shake.y_offset;

            magnitude_modifier * ((frequency_modifier * elapsed) + offset).sin()
        };

        // add shake
        Rect {
            x: self.camera_rect.x + x_shake as f32,
            y: self.camera_rect.y + y_shake as f32,
            w: self.camera_rect.w,
            h: self.camera_rect.h,
        }
    }

    fn setup_camera(&mut self) {
        let shaken_camera_rect = self.calculate_shaken_camera_rect();
        let mut camera = Camera2D::from_display_rect(shaken_camera_rect);
        self.apply_screen_shake_decays();
        camera.render_target = Some(self.render_target.clone());
        camera.zoom.y = -camera.zoom.y;

        self.camera = camera;
    }



    fn draw_memory_usage(&mut self) {
        if let Some(usage) = memory_stats::memory_stats() {
            let mb_usage = usage.physical_mem / 1000000;

            draw_text(&mb_usage.to_string(), 0., 100., 20., WHITE);

            //self.draw_commands.add_draw_command(10, DrawCommand::ClearBackground(ClearBackgroundParameters {color:BLACK}));

            // self.draw_commands.add_draw_command(
            //     10,
            //     DrawCommand::DrawText(
            //         DrawTextParameters {
            //             text: mb_usage.to_string(),
            //             position: Vec2 {
            //                 x: 0.,
            //                 y: 50.,
            //             },
            //             font_size: Some(10),
            //             ..Default::default()
            //         }
            //     )
            // );
        } else {
            draw_text("No memory stats", 0., 100., 20., WHITE);
        }
    }

    fn set_lighting_material_uniforms(&mut self) {

        let mut mouse_pos = vec2(mouse_position().0 / screen_width(), ((mouse_position().1 * -1. ) + screen_height() ) / screen_height());

        self.lighting_material.set_uniform("Resolution", vec2(screen_width(), screen_height()));
        self.lighting_material.set_uniform("LightPos", vec3(mouse_pos.x, mouse_pos.y, 0.5));
        self.lighting_material.set_uniform("AmbientColor", vec4(0.2, 0.2, 0.2, 0.002));
        self.lighting_material.set_uniform("LightColor", vec4(1., 1., 1., 0.2));
        self.lighting_material.set_uniform("Falloff", vec3(0.9, 0.9, 0.9));
        self.lighting_material.set_uniform("Radius", 0.56 as f32);
        self.lighting_material.set_texture("u_normals", self.normals_render_target.texture.clone());
    }
    async fn draw_world(&mut self) {
        self.setup_camera();

        let mut ctx: TickContext = TickContext::Client(ClientTickContext {
            normal_map_draw_commands: &mut self.normal_map_draw_commands,
            debug_strings: &mut self.debug_strings,
            material_loader: &mut self.material_loader,
            draw_commands: &mut self.draw_commands,
            start: &self.start,
            network_io: &mut self.network_io,
            last_tick_duration: &mut self.last_tick_duration,
            client_id: &mut self.client_id,
            camera_rect: &mut self.camera_rect,
            prefabs: &mut self.prefab_data,
            screen_shake: &mut self.screen_shake,
            sounds: &mut self.sounds,
            textures: &mut self.textures,
            camera: &mut self.camera,
            fonts: &self.fonts,
            graphics_config: &mut self.graphics_config,
        })
        .into();

        self.world.draw(&mut ctx);

        self.draw_commands
            .render(
                &mut self.debug_strings,
                &self.textures,
                Some(&self.camera),
                &self.fonts,
                &self.material_loader,
                true
            )
            .await;

        self.normal_map_draw_commands.render(
            &self.textures,
            &mut self.normals_render_target,
            self.camera_rect,
            &self.material_loader,
        );

        gl_use_material(&self.lighting_material);

        self.set_lighting_material_uniforms();

        draw_texture_ex(
            &self.render_target.texture,
            0.0,
            0.,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(screen_width(), screen_height())),
                ..Default::default()
            },
        );

        gl_use_default_material();

        if is_key_down(KeyCode::N) {
            draw_texture_ex(
                &self.normals_render_target.texture,
                0.,
                0.,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(screen_width(), screen_height())),
                    ..Default::default()
                },
            );
        }
    }

    async fn draw_hud(&mut self) {
        let mut ctx: TickContext = TickContext::Client(ClientTickContext {
            normal_map_draw_commands: &mut self.normal_map_draw_commands,
            debug_strings: &mut self.debug_strings,
            material_loader: &mut self.material_loader,
            draw_commands: &mut self.draw_commands,
            start: &self.start,
            network_io: &mut self.network_io,
            last_tick_duration: &mut self.last_tick_duration,
            client_id: &mut self.client_id,
            camera_rect: &mut self.camera_rect,
            prefabs: &mut self.prefab_data,
            screen_shake: &mut self.screen_shake,
            sounds: &mut self.sounds,
            textures: &mut self.textures,
            camera: &mut self.camera,
            fonts: &self.fonts,
            graphics_config: &mut self.graphics_config,
        })
        .into();
        let then = web_time::Instant::now();

        self.world.draw_hud(&mut ctx);

        self.draw_commands
            .render(
                &mut self.debug_strings,
                &self.textures,
                None,
                &self.fonts,
                &self.material_loader,
                false
            )
            .await;
    }
    pub async fn draw(&mut self) {
        

        self.draw_world().await;
        self.draw_hud().await;

        // hud stuff needs to be here for now and use the native draw functions until i add a draw_hud function
        draw_fps();

        for (i, debug_string) in self.debug_strings.iter().enumerate() {
            draw_text(debug_string, 0., 80. + (i * 20) as f32, 20., WHITE);
        }
        self.debug_strings.clear();

        // draw_text(&format!("Ping: {:?}", self.latency), 0., 80., 20., WHITE);
        // //self.draw_memory_usage();
        // draw_text(&format!("Draw world: {:?}", draw_commands_time), 0., 120., 20., WHITE);
        // draw_text(&format!("Render time: {:?}", render_time), 0., 140., 20., WHITE);
        // draw_text(&format!("Last tick time: {:?}", self.last_tick_duration), 0., 160., 20., WHITE);



        if is_key_released(KeyCode::H) {
            capture_frame();

            let e = macroquad::telemetry::drawcalls().len();
            log::debug!("{}", e);
        }

        let then = web_time::Instant::now();
        next_frame().await;

        self.debug_strings
            .push(format!("next_frame: {:?}", then.elapsed()));
    }

    pub fn apply_screen_shake_decays(&mut self) {
        // apply decays
        let x_frequency_decay =
            self.screen_shake.x_frequency_decay * self.last_tick_duration.as_secs_f64();
        let y_frequency_decay =
            self.screen_shake.y_frequency_decay * self.last_tick_duration.as_secs_f64();

        let x_intensity_decay =
            self.screen_shake.x_intensity_decay * self.last_tick_duration.as_secs_f64();
        let y_intensity_decay =
            self.screen_shake.y_intensity_decay * self.last_tick_duration.as_secs_f64();

        self.screen_shake.x_frequency =
            (self.screen_shake.x_frequency - x_frequency_decay).max(0.0);
        self.screen_shake.y_frequency =
            (self.screen_shake.y_frequency - y_frequency_decay).max(0.0);

        self.screen_shake.x_intensity =
            (self.screen_shake.x_intensity - x_intensity_decay).max(0.0);
        self.screen_shake.y_intensity =
            (self.screen_shake.y_intensity - y_intensity_decay).max(0.0);
    }
}

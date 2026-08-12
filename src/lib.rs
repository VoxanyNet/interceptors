use std::{
    collections::{HashMap, HashSet, VecDeque},
    f32::consts::PI,
    fmt::Debug,
    fs::read_to_string,
    net::{TcpListener, TcpStream},
    ops::Add,
    path::PathBuf,
    process::exit,
    str::FromStr,
};

use derive_more::From;
use ewebsock::{WsReceiver, WsSender};
use glamx::Vec3;
use include_dir::{Dir, include_dir};
use macroquad::{
    camera::{Camera2D, set_camera, set_default_camera}, color::{BLACK, Color, WHITE}, input::{KeyCode, is_key_down, is_key_released, mouse_position}, math::{Rect, Vec2, Vec4, vec2}, prelude::{Material, gl_use_default_material, gl_use_material, glam}, shapes::{DrawRectangleParams, draw_circle, draw_line, draw_rectangle, draw_rectangle_ex}, text::{Font, TextParams, draw_text_ex}, texture::{DrawTextureParams, RenderTarget, Texture2D, draw_texture_ex, render_target}, window::{clear_background, get_internal_gl},
};
use rapier2d::{
    parry::query::Ray,
    prelude::{ColliderBuilder, ColliderHandle, QueryFilter, RigidBodyHandle, Voxels},
};
use serde::{Deserialize, Serialize};
use strum::Display;
use tungstenite::WebSocket;

use crate::{
    all_keys::ALL_KEYS,
    font_loader::FontLoader,
    material_loader::{MaterialLoader, MaterialMeta},
    player::Facing,
    screen_shake::ScreenShakeParameters,
    server_texture_loader::ServerTextureLoader,
    sound_loader::SoundLoader,
    space::Space,
    texture_loader::ClientTextureLoader,
    updates::NetworkPacket,
    weapons::Weapon,
};

pub mod all_keys;
pub mod ambiance;
pub mod area;
pub mod background;
pub mod base_prop;
pub mod body_part;
pub mod bullet_trail;
pub mod button;
pub mod clip;
pub mod collider_groups;
pub mod computer;
pub mod decoration;
pub mod dropped_item;
pub mod enemy;
pub mod font_loader;
pub mod inventory;
pub mod junk;
pub mod machine_gun;
pub mod phone;
pub mod player;
pub mod screen_shake;
pub mod sound_loader;
pub mod space;
pub mod texture_loader;
pub mod updates;
pub mod weapon;
pub mod world;
//pub mod car;
pub mod base_prop_save;
pub mod compound_test;
pub mod connection;
pub mod dissolved_pixel;
pub mod drawable;
pub mod editor_context_menu;
pub mod fragment;
pub mod items;
pub mod material_loader;
pub mod prop;
pub mod prop_fragment;
pub mod prop_save;
pub mod props;
pub mod selectable_object_id;
pub mod server_texture_loader;
pub mod tile;
pub mod weapons;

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

const NORMAL_MAP_VERTEX_SHADER: &'static str = "#version 100
precision lowp float;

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
	//vec3 Intensity = Ambient + Diffuse * Attenuation;
    vec3 Intensity = Diffuse * Attenuation;
	vec3 FinalColor = DiffuseColor.rgb * Intensity;
    
	gl_FragColor = vColor * vec4(FinalColor, DiffuseColor.a);
}
";

const ROTATE_NORMAL_FRAGMENT_SHADER: &'static str = "#version 100
precision lowp float;


varying vec2 uv;
uniform sampler2D Texture;
uniform float rotation;

void main() {
    
    vec4 normal_raw = texture2D(Texture, uv);
    vec3 normal = normal_raw.rgb;

    if (normal_raw.a == 0.) {
        discard;
        return;
    }

    normal = normal * 2.0 - 1.0;

    float c = cos(rotation);
    float s = sin(rotation);

    mat2 rot = mat2(
        c, -s,
        s, c
    );

    normal.xy = rot * normal.xy;

    normal = normalize(normal);

    normal = normal * 0.5 + 0.5;

    gl_FragColor = vec4(normal, 1.0);
}
";

fn draw_rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
    let r = r.min(w * 0.5).min(h * 0.5);

    draw_rectangle(x + r, y, w - 2.0 * r, h, color);
    draw_rectangle(x, y + r, r, h - 2.0 * r, color);
    draw_rectangle(x + w - r, y + r, r, h - 2.0 * r, color);

    draw_circle(x + r, y + r, r, color);
    draw_circle(x + w - r, y + r, r, color);
    draw_circle(x + r, y + h - r, r, color);
    draw_circle(x + w - r, y + h - r, r, color);
}

pub fn flood_fill(start_point: glamx::IVec2, voxels: &Voxels) -> HashSet<glamx::IVec2> {
    let mut island_voxels = HashSet::new();
    // this is epic! ai made this though so i don't get the credit but i do understand what its doing which is more than what can be said for a lot of people
    // ^ FUCK this guy
    let mut traversal_queue: VecDeque<glamx::IVec2> = VecDeque::new();

    traversal_queue.push_back(start_point);
    island_voxels.insert(start_point);

    while let Some(current_voxel) = traversal_queue.pop_front() {
        let neighbors = [
            glamx::IVec2 {
                x: current_voxel.x + 1,
                y: current_voxel.y,
            },
            glamx::IVec2 {
                x: current_voxel.x - 1,
                y: current_voxel.y,
            },
            glamx::IVec2 {
                x: current_voxel.x,
                y: current_voxel.y + 1,
            },
            glamx::IVec2 {
                x: current_voxel.x,
                y: current_voxel.y - 1,
            },
        ];

        for neighbor in neighbors {
            if island_voxels.contains(&neighbor) {
                continue;
            }

            if let Some(state) = voxels.voxel_state(neighbor) {
                if !state.is_empty() {
                    island_voxels.insert(neighbor);

                    traversal_queue.push_back(neighbor);
                    continue;
                }
            }
        }
    }

    island_voxels
}
#[derive(Clone, Debug)]
pub struct IntersectionData {
    pub origin: glamx::Vec2,
    pub origin_collider: Option<ColliderHandle>,
    pub intersected_collider: ColliderHandle,
    pub intersection_vector: glamx::Vec2,
    pub distance: glamx::Vec2,
    pub intersection_point: glamx::Vec2,
}

pub fn get_intersections(
    origin: glamx::Vec2,
    space: &mut Space,
    intersection_vector: glamx::Vec2,
    origin_collider: Option<ColliderHandle>,
) -> Vec<IntersectionData> {
    let query_pipeline = space.broad_phase.as_query_pipeline(
        space.narrow_phase.query_dispatcher(),
        &space.rigid_body_set,
        &space.collider_set,
        QueryFilter::default(),
    );

    let ray = Ray::new(
        glamx::vec2(origin.x, origin.y),
        glamx::vec2(intersection_vector.x, intersection_vector.y),
    );
    let max_toi = 5000.0;
    let solid = true;
    let _filter = QueryFilter::default();

    let mut impacts = Vec::new();

    for (collider_handle, _, ray_intersection) in query_pipeline.intersect_ray(ray, max_toi, solid)
    {
        if let Some(origin_collider) = origin_collider {
            if origin_collider == collider_handle {
                continue;
            }
        };

        let intersection_point = ray.point_at(ray_intersection.time_of_impact);

        let pos = space
            .collider_set
            .get(collider_handle)
            .unwrap()
            .position()
            .translation;

        let distance: glamx::Vec2 = pos - origin;

        impacts.push(IntersectionData {
            origin,
            intersected_collider: collider_handle,
            intersection_vector,
            origin_collider,
            distance,
            intersection_point,
        });
    }

    impacts
}

pub fn angle_weapon_to_mouse(
    space: &mut Space,
    weapon: &mut dyn Weapon,
    body_rigid_body_handle: RigidBodyHandle,
    cursor_pos_rapier: glamx::Vec2,
    facing: Facing,
) {
    let shotgun_joint_handle = match weapon.player_joint_handle() {
        Some(shotgun_joint_handle) => shotgun_joint_handle,
        None => return,
    };

    // lol
    let body_body = space
        .rigid_body_set
        .get_mut(body_rigid_body_handle)
        .unwrap();

    let _body_body_pos = Vec2::new(body_body.translation().x, body_body.translation().y);

    let weapon_pos = space
        .rigid_body_set
        .get(weapon.rigid_body_handle().unwrap())
        .unwrap()
        .translation();

    let angle_to_mouse = get_angle_between_rapier_points(
        glamx::Vec2::new(weapon_pos.x, weapon_pos.y),
        cursor_pos_rapier,
    );

    let shotgun_joint = space
        .impulse_joint_set
        .get_mut(shotgun_joint_handle, true)
        .unwrap();

    let shotgun_joint_data = shotgun_joint.data.as_revolute_mut().unwrap();

    // anchor the shotgun in a different position if its supposed to be on our right side
    let shotgun_anchor_pos = match facing {
        Facing::Right => glamx::vec2(-30., 0.),
        Facing::Left => glamx::vec2(30., 0.),
    };

    shotgun_joint_data.set_local_anchor2(shotgun_anchor_pos);

    let target_angle = match facing {
        Facing::Right => -angle_to_mouse + (PI / 2.),
        Facing::Left => (angle_to_mouse + (PI / 2.)) * -1.,
    };

    if target_angle.abs() > 0.799 {
        // dont try to set the angle if we know its beyond the limit
        return;
    }

    shotgun_joint_data.set_motor_position(target_angle, 3000., 50.);

    return;
}
pub struct SwapIter<'a, T> {
    vec: &'a mut Vec<T>,
    index: usize,
}

impl<'a, T> SwapIter<'a, T> {
    pub fn new(collection: &'a mut Vec<T>) -> Self {
        Self {
            vec: collection,
            index: 0,
        }
    }

    pub fn next(&mut self) -> (&mut Vec<T>, T) {
        let element = self.vec.swap_remove(self.index);

        (&mut self.vec, element)

        // dont increment to the next index because we just removed an element which implicity "increments" the index
    }

    pub fn restore(&mut self, element: T) {
        // return the element to the vector
        self.vec.push(element);

        // swap the restored element back to its original position
        let len = self.vec.len();
        self.vec.swap(len - 1, self.index);

        self.index += 1;
    }

    pub fn not_done(&self) -> bool {
        self.index < self.vec.len()
    }
}

pub fn collider_from_texture_size(texture_size: Vec2) -> ColliderBuilder {
    ColliderBuilder::cuboid(texture_size.x / 2., texture_size.y / 2.)
}

pub fn is_key_down_exclusive(required: &[KeyCode]) -> bool {
    // All required keys must be down
    if !required.iter().all(|&k| is_key_down(k)) {
        return false;
    }

    // No other keys must be down
    for &key in ALL_KEYS.iter() {
        if !required.contains(&key) && is_key_down(key) {
            return false;
        }
    }

    true
}

pub fn is_key_released_exclusive(required: &[KeyCode]) -> bool {
    // All required keys must be down
    if !required.iter().all(|&k| is_key_released(k)) {
        return false;
    }

    // No other keys must be down
    for &key in ALL_KEYS.iter() {
        if !required.contains(&key) && (is_key_down(key) || is_key_released(key)) {
            return false;
        }
    }

    true
}

pub fn rapier_to_macroquad(rapier_coords: glamx::Vec2) -> Vec2 {
    Vec2 {
        x: rapier_coords.x,
        y: (rapier_coords.y * -1.) + 720.,
    }
}

pub fn uuid_string() -> String {
    let mut buf = [0u8; 4];
    getrandom::getrandom(&mut buf).unwrap();
    u32::from_be_bytes(buf).to_string()
}

pub fn uuid_u64() -> u64 {
    // WTF
    let mut buf = [0u8; 8];
    getrandom::getrandom(&mut buf).unwrap();
    u64::from_be_bytes(buf)
}

#[cfg(target_arch = "wasm32")]
fn normalize_path(path: &PathBuf) -> PathBuf {
    let s = path.to_string_lossy().replace('\\', "/");

    PathBuf::from(s)
}

// #[cfg(not(target_arch = "wasm32"))]
// fn normalize_path(path: &PathBuf) -> PathBuf {
//     path.clone()
// }

#[cfg(target_os = "windows")]
fn normalize_path(path: &PathBuf) -> PathBuf {
    let s = path.to_string_lossy().replace("\\", "/");

    PathBuf::from(s)
}

#[cfg(target_os = "linux")]
fn normalize_path(path: &PathBuf) -> PathBuf {
    let s = path.to_string_lossy().replace("\\", "/");

    PathBuf::from(s)
}

#[cfg(target_os = "macos")]
fn normalize_path(path: &PathBuf) -> PathBuf {
    let s = path.to_string_lossy().replace("\\", "/");

    PathBuf::from(s)
}

pub fn draw_texture_onto_physics_body(
    ctx: &mut TickContext,
    layer: u32,
    rigid_body_handle: RigidBodyHandle,
    collider_handle: ColliderHandle,
    space: &Space,
    texture_path: &PathBuf,
    flip_x: bool,
    flip_y: bool,
    additional_rotation: f32,
) {
    let rigid_body = space.rigid_body_set.get(rigid_body_handle).unwrap();
    let collider = space.collider_set.get(collider_handle).unwrap();

    // use the shape to define how large we should draw the texture
    // maybe we should change this
    let shape = collider.shape().as_cuboid().unwrap();

    let position = rigid_body.position().translation;
    let body_rotation = rigid_body.rotation().angle();

    let draw_pos = rapier_to_macroquad(position);

    ctx.add_draw_command(
        layer,
        DrawCommand::DrawTexture(DrawTextureParameters {
            texture: texture_path.clone(),
            position: Vec2 {
                x: draw_pos.x - shape.half_extents.x,
                y: draw_pos.y - shape.half_extents.y,
            },
            color: WHITE,
            params: DrawTextureParams {
                dest_size: Some(vec2(shape.half_extents.x * 2., shape.half_extents.y * 2.)),
                source: None,
                rotation: (body_rotation * -1.) + additional_rotation,
                flip_x,
                flip_y,
                pivot: None,
            },
        }),
    );
}

pub fn contains_point(collider_handle: ColliderHandle, space: &mut Space, point: Vec2) -> bool {
    let query_pipeline = space.broad_phase.as_query_pipeline(
        space.narrow_phase.query_dispatcher(),
        &space.rigid_body_set,
        &space.collider_set,
        QueryFilter::default(),
    );

    for (handle, _) in query_pipeline.intersect_point(glamx::vec2(point.x, point.y)) {
        if handle == collider_handle {
            return true;
        }
    }

    return false;
}

pub fn draw_hitbox(
    ctx: &mut TickContext,
    layer: u32,
    space: &Space,
    rigid_body_handle: RigidBodyHandle,
    collider_handle: ColliderHandle,
    color: Color,
) {
    let rigid_body = space.rigid_body_set.get(rigid_body_handle).unwrap();
    let collider = space.collider_set.get(collider_handle).unwrap();

    let shape = collider.shape().as_cuboid().unwrap();

    let position = collider.position().translation;
    let rotation = rigid_body.rotation().angle();

    let draw_pos = rapier_to_macroquad(position);

    ctx.add_draw_command(
        layer,
        DrawCommand::DrawRectangle(DrawRectangleParameters {
            position: draw_pos,
            size: Vec2::new(shape.half_extents.x * 2., shape.half_extents.y * 2.),
            offset: Some(macroquad::math::Vec2::new(0.5, 0.5)),
            rotation: Some(rotation * -1.),
            color: Some(color),
        }),
    );
}

pub fn mouse_world_pos(camera_rect: &Rect) -> Vec2 {
    let mouse_pos = mouse_position();

    let mut camera = Camera2D::from_display_rect(*camera_rect);
    camera.zoom.y = -camera.zoom.y;

    camera.screen_to_world(mouse_pos.into())
}

pub fn rapier_mouse_world_pos(camera_rect: &Rect) -> glamx::Vec2 {
    let pos = macroquad_to_rapier(&mouse_world_pos(camera_rect));

    glamx::Vec2::new(pos.x, pos.y)
}

pub fn get_angle_to_mouse(point: Vec2, camera_rect: &Rect) -> f32 {
    let mouse_pos = rapier_mouse_world_pos(camera_rect);

    let distance_to_mouse = Vec2::new(mouse_pos.x - point.x, mouse_pos.y - point.y);

    distance_to_mouse.x.atan2(distance_to_mouse.y)
}

pub fn get_angle_between_rapier_points(point_1: glamx::Vec2, point_2: glamx::Vec2) -> f32 {
    let distance_to_mouse = Vec2::new(point_2.x - point_1.x, point_2.y - point_1.y);

    distance_to_mouse.x.atan2(distance_to_mouse.y)
}

pub struct ClientIO {
    pub send: WsSender,
    pub receive: WsReceiver,
    pub packet_queue: Vec<NetworkPacket>,
}

impl ClientIO {
    pub fn send_network_packet(&mut self, packet: NetworkPacket) {
        self.packet_queue.push(packet);
    }

    pub fn flush(&mut self) {
        let packet_queue_json = serde_json::to_string(&self.packet_queue).unwrap();
        let packet_queue_bytes = packet_queue_json.as_bytes().to_vec();

        self.send
            .send(ewebsock::WsMessage::Binary(packet_queue_bytes));

        self.packet_queue.clear();
    }

    pub fn receive_packets(&mut self) -> Vec<NetworkPacket> {
        let mut packets: Vec<NetworkPacket> = Vec::new();

        loop {
            let network_packet_bytes = match self.receive.try_recv() {
                Some(event) => {
                    match event {
                        ewebsock::WsEvent::Opened => todo!("unhandled 'Opened' event"),
                        ewebsock::WsEvent::Message(message) => match message {
                            ewebsock::WsMessage::Binary(bytes) => bytes,
                            _ => todo!(
                                "unhandled message type when trying to receive packet from server"
                            ),
                        },
                        ewebsock::WsEvent::Error(_error) => {
                            return Vec::new();
                            // this is stupid
                            // if error.contains("A non-blocking socket operation could not be completed immediately)") {
                            //     println!("io error: {}", error);
                            //     return Vec::new();
                            // }
                            //todo!("unhandled 'Error' event when trying to receive update from server: {}", error)
                        }
                        ewebsock::WsEvent::Closed => todo!("server closed"),
                    }
                }
                None => break, // this means there are no more updates
            };

            let network_packet_json = String::from_utf8(network_packet_bytes).unwrap();

            let mut network_packets: Vec<NetworkPacket> =
                serde_json::from_str(&network_packet_json).unwrap();

            packets.append(&mut network_packets);
        }

        packets
    }
}

pub fn draw_preview(
    ctx: &mut TickContext,
    size: f32,
    draw_pos: Vec2,
    color: Option<Color>,
    rotation: f32,
    texture_path: &PathBuf,
    layer: u32,
) {
    let textures = match ctx.textures() {
        TextureLoader::Client(client_texture_loader) => client_texture_loader,
        TextureLoader::Server(_server_texture_loader) => panic!(),
    };

    let color = color.unwrap_or(WHITE);

    let dest_size = get_preview_resolution(size, textures, texture_path);

    let mut params = DrawTextureParams::default();

    params.dest_size = Some(dest_size);

    params.rotation = rotation;

    ctx.add_draw_command(
        layer,
        DrawCommand::DrawTexture(DrawTextureParameters {
            texture: texture_path.clone(),
            position: Vec2 {
                x: draw_pos.x,
                y: draw_pos.y + (size - dest_size.x), // sit on the bottom if that makes sense ,
            },
            color,
            params,
        }),
    );
}
pub fn get_preview_resolution(
    size: f32,
    textures: &ClientTextureLoader,
    texture_path: &PathBuf,
) -> Vec2 {
    let texture = textures.get(texture_path);

    // size represents the max size in pixels a pixel can be in either width or height BUT we dont want to change the aspect ratio so hence this magic
    return match texture.width() > texture.height() {
        true => {
            // height conforms to width
            let ratio = texture.height() / texture.width();

            Vec2::new(size, size * ratio)
        }
        false => {
            // width conforms to height
            let ratio = texture.width() / texture.height();

            Vec2::new(size * ratio, size)
        }
    };
}

#[derive(Hash, PartialEq, Eq, Serialize, Deserialize, Debug, Clone, Copy)]
pub struct ClientId {
    id: u64,
}
impl ClientId {
    pub fn new() -> Self {
        Self { id: uuid_u64() }
    }
}
pub struct ServerIO {
    pub clients: HashMap<ClientId, WebSocket<TcpStream>>,
    pub listener: TcpListener,
    queued_packets: HashMap<ClientId, Vec<NetworkPacket>>,
}

impl ServerIO {
    pub fn new() -> Self {
        let listener = match TcpListener::bind("0.0.0.0:5560") {
            Ok(listener) => listener,
            Err(error) => panic!("failed to bind listener: {}", error),
        };

        match listener.set_nonblocking(true) {
            Ok(_) => {}
            Err(error) => panic!("failed to set server as non blocking: {}", error),
        };

        Self {
            clients: HashMap::new(),
            listener,
            queued_packets: HashMap::new(),
        }
    }

    /// Send the queued packets and return disconnected client ids
    pub fn flush(&mut self, total_sent_bytes: &mut usize) -> Vec<ClientId> {
        let mut disconnected_clients: Vec<ClientId> = Vec::new();

        for (client_id, client) in &mut self.clients {
            let queued_packets = match self.queued_packets.get(client_id) {
                Some(queued_packets) => {
                    if queued_packets.len() == 0 {
                        continue;
                    }

                    queued_packets
                }
                None => panic!("didn't have a packet queue for client: {:?}", client_id),
            };

            let queued_packets_json = serde_json::to_string(&queued_packets).unwrap();
            let bytes = queued_packets_json.as_bytes();

            *total_sent_bytes += bytes.len();

            match client.send(tungstenite::Message::Binary(bytes.into())) {
                Ok(_) => {
                    self.queued_packets.get_mut(client_id).unwrap().clear();
                }
                Err(_) => {
                    disconnected_clients.push(*client_id);
                }
            }
        }

        for client in &disconnected_clients {
            self.clients.remove(&client).unwrap();
            self.queued_packets.remove(&client);
        }

        disconnected_clients
    }

    pub fn send_all_except(&mut self, packet: NetworkPacket, except: ClientId) {
        for client_id in &mut self.clients.keys() {
            if *client_id == except {
                continue;
            }

            let queued_packets = self.queued_packets.get_mut(client_id).unwrap();

            queued_packets.push(packet.clone());
        }
    }

    pub fn send_all_clients(&mut self, packet: NetworkPacket) {
        for client_id in &mut self.clients.keys() {
            let queued_packets = self.queued_packets.get_mut(client_id).unwrap();

            queued_packets.push(packet.clone());
        }
    }

    pub fn send_client(&mut self, client_id: ClientId, packet: NetworkPacket) {
        let queued_packets = self.queued_packets.get_mut(&client_id).unwrap();

        queued_packets.push(packet);
    }

    pub fn accept_new_client(&mut self) -> Option<ClientId> {
        match self.listener.accept() {
            Ok((stream, address)) => {
                log::info!("Received new connection from address: {}", address);

                stream.set_nonblocking(true).map_err(|e| {
                    log::error!("Failed to set new client as non blocking: {}", e);
                    exit(1)
                });

                let mut websocket_stream = loop {
                    match tungstenite::accept(stream.try_clone().expect("failed to clone stream")) {
                        Ok(websocket_stream) => break websocket_stream,
                        Err(error) => {
                            match error {
                                tungstenite::HandshakeError::Interrupted(_) => continue, // try again if the handshake isnt done yet
                                tungstenite::HandshakeError::Failure(error) => {
                                    panic!("handshake failed with new client: {}", error)
                                }
                            }
                        }
                    };
                };

                let client_id: ClientId = loop {
                    match websocket_stream.read() {
                        Ok(message) => match message {
                            tungstenite::Message::Binary(bytes) => {
                                let json = String::from_utf8(bytes).unwrap();

                                break serde_json::from_str(&json).unwrap();
                            }
                            _ => {
                                panic!(
                                    "client tried to send non binary data when sending client id"
                                )
                            }
                        },
                        Err(error) => {
                            match error {
                                tungstenite::Error::Io(error) => {
                                    match error.kind() {
                                        std::io::ErrorKind::WouldBlock => {
                                            // keep waiting until the client sends the client id
                                            continue;
                                        }
                                        _ => {
                                            panic!(
                                                "an error occured while reading the client's id: {}",
                                                error
                                            )
                                        }
                                    }
                                }
                                _ => {
                                    panic!(
                                        "an error occured while reading the client's id: {}",
                                        error
                                    )
                                }
                            }
                        }
                    }
                };

                log::info!("New client connected");

                self.clients.insert(client_id, websocket_stream);

                self.queued_packets.insert(client_id, Vec::new());

                return Some(client_id);
            }
            Err(error) => {
                match error.kind() {
                    std::io::ErrorKind::WouldBlock => return None, // no new clients

                    _ => {
                        log::warn!("Something went wrong trying to accept a new client");
                        return None;
                    }
                }
            }
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Light {
    position: Vec2,
    radius: f32,
    color: Vec4,
}

pub struct NormalsCommands {
    commands: HashMap<u32, HashMap<u32, Vec<NormalsCommand>>>,
}

impl NormalsCommands {
    pub fn clear(&mut self) {
        self.commands.clear();
    }
    pub fn new() -> Self {
        Self {
            commands: HashMap::new(),
        }
    }

    /// Resets to default camera upon completion
    pub fn render(
        &mut self,
        textures: &ClientTextureLoader,
        normals_render_targets: &mut HashMap<u32, RenderTarget>,
        // normals need to line up with the diffuse camera
        diffuse_camera_rect: Rect,
        materials: &MaterialLoader,
        
    ) {
        let mut light_layers: Vec<u32> = self.commands.keys().cloned().collect();

        light_layers.sort();

        // drop any light layer render targets that aren't referenced in the commands
        let mut layers_to_drop: Vec<u32> = vec![];
        for lighting_layer in normals_render_targets.keys() {
            if !light_layers.contains(lighting_layer) {
                layers_to_drop.push(*lighting_layer);
            }
        }
        for lighting_layer in layers_to_drop {
            log::debug!("Dropping lighting layer: {:?}", lighting_layer);
            normals_render_targets.remove(&lighting_layer);
        }

        let mut camera = Camera2D::from_display_rect(diffuse_camera_rect);

        camera.zoom.y = -camera.zoom.y;

        let rotate_normals_material = materials.get("materials/rotate_normals");

        gl_use_material(&rotate_normals_material);

        for light_layer in light_layers {
            let render_target = match normals_render_targets.get(&light_layer) {
                Some(render_target) => render_target,
                None => {
                    let new_render_target =
                        render_target(diffuse_camera_rect.w as u32, diffuse_camera_rect.h as u32);

                    new_render_target
                        .texture
                        .set_filter(macroquad::texture::FilterMode::Nearest);

                    normals_render_targets.insert(light_layer, new_render_target);

                    normals_render_targets.get(&light_layer).unwrap()
                }
            };

            // update the camera to use this lighting layer's render target
            camera.render_target = Some(render_target.clone());

            set_camera(&camera);

            // clear background for this lighting layer
            clear_background(Color::new(0., 0., 0., 0.));

            let mut draw_layers: Vec<u32> = self
                .commands
                .get(&light_layer)
                .unwrap()
                .keys()
                .cloned()
                .collect();

            draw_layers.sort();

            for draw_layer in draw_layers {
                let commands = self
                    .commands
                    .get(&light_layer)
                    .unwrap()
                    .get(&draw_layer)
                    .unwrap();

                for command in commands {
                    match command {
                        NormalsCommand::DrawNormal(draw_normal_parameters) => {
                            rotate_normals_material.set_uniform(
                                "rotation",
                                // use negative of texture rotation
                                -draw_normal_parameters.params.rotation,
                            );

                            let texture = &draw_normal_parameters.texture;
                            draw_texture_ex(
                                texture,
                                draw_normal_parameters.position.x,
                                draw_normal_parameters.position.y,
                                WHITE,
                                draw_normal_parameters.params.clone(),
                            );
                        }
                        // NormalsCommand::UseMaterial(use_material_parameters) => {
                        //     gl_use_material(&use_material_parameters.material);
                        // }

                        // NormalsCommand::Flush => unsafe {
                        //     get_internal_gl().flush();
                        // },

                        // NormalsCommand::UseDefaultMaterial => {
                        //     gl_use_material(&rotate_normals_material);
                        // }
                        // NormalsCommand::SetMaterialTexture(params) => {
                        //     params
                        //         .material
                        //         .set_texture(&params.texture_name, params.texture.clone());
                        // }
                        // NormalsCommand::SetMaterialUniformParameters(params) => {
                        //     match params.uniform {
                        //         UniformType::Float1(uniform) => {
                        //             params.material.set_uniform(&params.uniform_name, uniform);
                        //         }
                        //         UniformType::Float2(uniform) => {
                        //             params.material.set_uniform(&params.uniform_name, uniform);
                        //         }
                        //         UniformType::Float3(uniform) => {
                        //             params.material.set_uniform(&params.uniform_name, uniform);
                        //         }
                        //     }
                        // },
                        _ => unimplemented!() // some of these commands causes huge performance losses
                    }
                }
            }
        }

        gl_use_default_material();

        set_default_camera();
        
        self.clear();
    }
    pub fn add_command(&mut self, lighting_layer: u32, draw_layer: u32, command: NormalsCommand) {
        let lighting_layer = match self.commands.get_mut(&lighting_layer) {
            Some(lighting_layer) => lighting_layer,
            None => {
                self.commands.insert(lighting_layer, HashMap::new());

                self.commands.get_mut(&lighting_layer).unwrap()
            }
        };

        let draw_layer = match lighting_layer.get_mut(&draw_layer) {
            Some(draw_layer) => draw_layer,
            None => {
                lighting_layer.insert(draw_layer, Vec::new());

                lighting_layer.get_mut(&draw_layer).unwrap()
            }
        };

        draw_layer.push(command);
    }
}

#[derive(Debug, From)]
pub enum NormalsCommand {
    DrawNormal(DrawNormalParameters),
    UseMaterial(UseMaterialParameters),
    UseDefaultMaterial, // Use the default rotate_normals material
    SetMaterialTexture(SetMaterialTextureParameters),
    SetMaterialUniformParameters(SetMaterialUniformParameters),
    Flush,
}

#[derive(Debug, From)]
pub struct DrawNormalParameters {
    pub texture: Texture2D,
    pub position: Vec2,
    pub params: DrawTextureParams,
}

#[derive(Debug, From)]
pub struct DrawLightParameters {
    position: Vec2,
    color: Color,
    radius: f32,
}

pub struct DrawCommands {
    commands: HashMap<u32, Vec<DrawCommand>>,
    current_material: Option<PathBuf>, // store the currently active material so we can switch back to it
}

impl DrawCommands {
    pub fn new() -> Self {
        Self {
            commands: HashMap::new(),
            current_material: None,
        }
    }

    pub fn command_count(&self) -> usize {
        let mut command_count = 0;
        for layer in self.get_layers() {
            let commands = self.commands.get(&layer).unwrap();

            command_count += commands.len();
        }

        command_count
    }

    pub fn clear(&mut self) {
        self.commands.clear();
    }

    pub fn add_draw_command(&mut self, layer: u32, command: DrawCommand) {
        let layer = match self.commands.get_mut(&layer) {
            Some(layer) => layer,
            None => {
                self.commands.insert(layer, vec![]);

                self.commands.get_mut(&layer).unwrap()
            }
        };

        layer.push(command);
    }

    pub fn get_layers(&self) -> Vec<u32> {
        let mut commands: Vec<u32> = self.commands.keys().cloned().collect();

        commands.sort();

        commands
    }

    pub async fn render(
        &mut self,
        debug_strings: &mut Vec<String>,
        textures: &ClientTextureLoader,
        default_camera: Option<&Camera2D>,
        fonts: &FontLoader,
        _materials: &MaterialLoader,
        clear: bool, // your not a real coder!!!!

        
    ) {

        

        if let Some(default_camera) = default_camera {
            set_camera(default_camera);
        }

        if clear {
            clear_background(BLACK);
        }

        let layers = self.get_layers();

        let mut draw_texture_direct_duration = web_time::Duration::ZERO;
        let mut draw_texture_direct_count = 0;

        let mut set_material_texture_duration = web_time::Duration::ZERO;
        let mut set_material_texture = 0;

        let mut draw_texture_duration = web_time::Duration::ZERO;
        let mut draw_texture_count = 0;

        let mut set_camera_duration = web_time::Duration::ZERO;
        let mut set_camera_count = 0;

        let mut clear_background_duration = web_time::Duration::ZERO;
        let mut clear_background_count = 0;

        let mut draw_rectangle_duration = web_time::Duration::ZERO;
        let mut draw_rectangle_count = 0;

        let mut reset_to_default_camera_duration = web_time::Duration::ZERO;
        let mut reset_to_default_count = 0;

        let mut draw_line_duration = web_time::Duration::ZERO;
        let mut draw_line_count = 0;

        let mut draw_text_duration = web_time::Duration::ZERO;
        let mut draw_text_count = 0;

        let mut use_material_duration = web_time::Duration::ZERO;
        let mut use_material_count = 0;

        let mut use_default_material_duration = web_time::Duration::ZERO;
        let mut use_default_material_count = 0;

        let mut flush_duration = web_time::Duration::ZERO;
        let mut flush_count = 0;

        let mut texture_counts: HashMap<PathBuf, u32> = HashMap::new();

        for layer in layers {
            let commands = self.commands.get(&layer).unwrap();

            for command in commands {
                // match command {
                //     DrawCommand::DrawTexture(command) => {
                //         log::debug!("{:?}", command);
                //     },
                //     DrawCommand::UseMaterial(command) => {
                //         log::debug!("{:?}", command);
                //     }
                //     DrawCommand::SetMaterialTexture(command) => {
                //         log::debug!("{:?}", command)
                //     }
                //     _ => {}
                // }

                match command {
                    DrawCommand::Flush => {
                        let then = web_time::Instant::now();
                        unsafe {
                            get_internal_gl().flush();
                        }
                        flush_duration += then.elapsed();
                        flush_count += 1;
                    }

                    DrawCommand::DrawTextureDirect(params) => {
                        let then = web_time::Instant::now();
                        draw_texture_ex(
                            &params.texture,
                            params.position.x,
                            params.position.y,
                            params.color,
                            params.params.clone(),
                        );
                        draw_texture_direct_duration += then.elapsed();
                        draw_texture_direct_count += 1;
                    }
                    DrawCommand::SetMaterialTexture(params) => {
                        let then = web_time::Instant::now();

                        params
                            .material
                            .set_texture(&params.texture_name, params.texture.clone());

                        set_material_texture_duration += then.elapsed();
                        set_material_texture += 1;
                    }
                    DrawCommand::DrawTexture(params) => {
                        let then = web_time::Instant::now();

                        let texture = textures.get(&params.texture);

                        let count = match texture_counts.get_mut(&params.texture) {
                            Some(i) => i,
                            None => {
                                texture_counts.insert(params.texture.clone(), 0);
                                texture_counts.get_mut(&params.texture).unwrap()
                            }
                        };

                        *count += 1;

                        draw_texture_ex(
                            texture,
                            params.position.x,
                            params.position.y,
                            params.color,
                            params.params.clone(),
                        );

                        draw_texture_duration += then.elapsed();
                        draw_texture_count += 1;
                    }
                    DrawCommand::SetCamera(params) => {
                        let then = web_time::Instant::now();
                        let mut camera = Camera2D::from_display_rect(params.rect);
                        camera.render_target = params.render_target.clone();
                        camera.zoom.y = -camera.zoom.y;
                        set_camera(&camera);

                        set_camera_duration += then.elapsed();
                        set_camera_count += 1;
                    }
                    DrawCommand::ClearBackground(params) => {
                        let then = web_time::Instant::now();
                        clear_background(params.color);

                        clear_background_duration += then.elapsed();
                        clear_background_count += 1;
                    }
                    DrawCommand::DrawRectangle(params) => {
                        let then = web_time::Instant::now();
                        draw_rectangle_ex(
                            params.position.x,
                            params.position.y,
                            params.size.x,
                            params.size.y,
                            DrawRectangleParams {
                                offset: params.offset.unwrap_or_default(),
                                rotation: params.rotation.unwrap_or_default(),
                                color: params.color.unwrap_or_default(),
                            },
                        );

                        draw_rectangle_duration += then.elapsed();
                        draw_rectangle_count += 1;
                    }
                    DrawCommand::ResetToDefaultCamera => {
                        let then = web_time::Instant::now();

                        if let Some(default_camera) = default_camera {
                            set_camera(default_camera);
                        } else {
                            set_default_camera();
                        }

                        reset_to_default_camera_duration += then.elapsed();
                        reset_to_default_count += 1;
                    }
                    DrawCommand::DrawLine(params) => {
                        let then = web_time::Instant::now();
                        draw_line(
                            params.start.x,
                            params.start.y,
                            params.end.x,
                            params.end.y,
                            params.thickness,
                            params.color,
                        );
                        draw_line_duration += then.elapsed();
                        draw_line_count += 1;
                    }
                    DrawCommand::DrawText(params) => {
                        let then = web_time::Instant::now();

                        let font: Option<Font> = if let Some(font_path) = &params.font {
                            Some(fonts.get(font_path.to_path_buf()))
                        } else {
                            None
                        };

                        draw_text_ex(
                            &params.text,
                            params.position.x,
                            params.position.y,
                            TextParams {
                                font: font.as_ref(),
                                font_size: params.font_size.unwrap_or(20),
                                font_scale: 1.,
                                font_scale_aspect: 1.,
                                rotation: params.rotation.unwrap_or_default(),
                                color: params.color.unwrap_or_default(),
                            },
                        );

                        draw_text_duration += then.elapsed();
                        draw_text_count += 1;
                    }
                    DrawCommand::UseMaterial(params) => {
                        let then = web_time::Instant::now();

                        gl_use_material(&params.material);

                        use_material_duration += then.elapsed();
                        use_material_count += 1;
                    }
                    DrawCommand::UseDefaultMaterial => {
                        let then = web_time::Instant::now();
                        gl_use_default_material();

                        use_default_material_duration += then.elapsed();
                        use_default_material_count += 1;
                    }
                    DrawCommand::SetMaterialUniform(params) => {
                        // stupid
                        match params.uniform {
                            UniformType::Float1(uniform) => {
                                params.material.set_uniform(&params.uniform_name, uniform)
                            }
                            UniformType::Float2(uniform) => {
                                params.material.set_uniform(&params.uniform_name, uniform)
                            }
                            UniformType::Float3(uniform) => {
                                params.material.set_uniform(&params.uniform_name, uniform)
                            }
                        }
                    }
                }
            }
        }

        //log::debug!("{:?}", serde_json::to_string_pretty(&texture_counts));
        //log::debug!("--------");

        debug_strings.push(format!(
            "Draw texture direct: {:?}, {}",
            draw_texture_direct_duration, draw_texture_direct_count
        ));
        debug_strings.push(format!(
            "Set material texture: {:?}, {}",
            set_material_texture_duration, set_material_texture
        ));
        debug_strings.push(format!(
            "Draw texture: {:?}, {}",
            draw_texture_duration, draw_texture_count
        ));
        debug_strings.push(format!(
            "Set camera: {:?}, {}",
            set_camera_duration, set_camera_count
        ));

        debug_strings.push(format!(
            "Clear background: {:?}, {}",
            clear_background_duration, clear_background_count
        ));

        debug_strings.push(format!(
            "Draw rectangle: {:?}, {}",
            draw_rectangle_duration, draw_rectangle_count
        ));

        debug_strings.push(format!(
            "Reset to default camera: {:?}, {}",
            reset_to_default_camera_duration, reset_to_default_count
        ));

        debug_strings.push(format!(
            "Draw line: {:?}, {}",
            draw_line_duration, draw_line_count
        ));

        debug_strings.push(format!(
            "Draw text: {:?}, {}",
            draw_text_duration, draw_text_count
        ));
        debug_strings.push(format!(
            "Use material: {:?}, {}",
            use_material_duration, use_material_count
        ));

        debug_strings.push(format!(
            "Use default material: {:?}, {}",
            use_default_material_duration, use_default_material_count
        ));

        debug_strings.push(format!("Flush: {:?}, {}", flush_duration, flush_count));

        self.clear();

        set_default_camera();
    }
}

pub struct Config {
    pub max_dissolved_pixels: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_dissolved_pixels: 1,
        }
    }
}

pub struct ClientTickContext<'a> {
    pub graphics_config: &'a mut Config,
    pub network_io: &'a mut ClientIO,
    pub last_tick_duration: &'a web_time::Duration,
    pub client_id: &'a ClientId,
    pub camera_rect: &'a mut Rect,
    pub prefabs: &'a Prefabs,
    pub screen_shake: &'a mut ScreenShakeParameters,
    pub sounds: &'a mut SoundLoader,
    pub textures: &'a ClientTextureLoader,
    pub camera: &'a Camera2D,
    pub start: &'a web_time::Instant,
    pub draw_commands: &'a mut DrawCommands,
    pub normal_map_draw_commands: &'a mut NormalsCommands,
    pub material_loader: &'a mut MaterialLoader,
    pub fonts: &'a FontLoader,
    pub debug_strings: &'a mut Vec<String>,
}

pub struct ServerTickContext<'a> {
    pub network_io: &'a mut ServerIO,
    pub last_tick_duration: web_time::Duration,
    pub config: &'a mut Config,
}

pub struct EditorTickContext<'a> {
    pub e: &'a bool,
    pub camera_rect: &'a mut Rect,
    pub current_mode: &'a EditorMode,
    pub cursor: &'a mut glam::Vec2,
    pub rapier_cursor: &'a glamx::Vec2,
    pub textures: &'a ClientTextureLoader,
    pub draw_commands: &'a mut DrawCommands,
    pub normal_map_draw_commands: &'a mut NormalsCommands,
    pub material_loader: &'a mut MaterialLoader,
    pub fonts: &'a FontLoader,
}

#[derive(Display, PartialEq, Clone, Copy)]
pub enum EditorMode {
    PrefabPlacement,
    SetSpawnPoint,
    TilePlacement,
    Select,
}

/// This needs a better name
#[derive(Debug, From, Clone, Serialize, Deserialize, PartialEq, Copy)]
pub enum Owner {
    ClientId(ClientId),
    Server,
    Editor,
}

#[derive(From)]
pub enum TickContext<'a> {
    Client(ClientTickContext<'a>),
    Server(ServerTickContext<'a>),
    Editor(EditorTickContext<'a>),
}

impl<'a> TickContext<'a> {
    pub fn id(&self) -> Owner {
        match self {
            TickContext::Client(client_tick_context) => {
                Owner::ClientId(*client_tick_context.client_id)
            }
            TickContext::Server(_server_tick_context) => Owner::Server,
            TickContext::Editor(_) => Owner::Editor,
        }
    }

    pub fn push_debug_string(&mut self, debug_string: String) {
        match self {
            TickContext::Client(client_tick_context) => {
                client_tick_context.debug_strings.push(debug_string);
            }
            TickContext::Server(_server_tick_context) => {}
            TickContext::Editor(_editor_tick_context) => {}
        }
    }

    pub fn textures(&self) -> TextureLoader<'_> {
        match self {
            TickContext::Client(client_tick_context) => client_tick_context.textures.into(),
            TickContext::Server(_server_tick_context) => todo!(),
            TickContext::Editor(editor_tick_context) => editor_tick_context.textures.into(),
        }
    }

    pub fn material_loader(&self) -> &MaterialLoader {
        match self {
            TickContext::Client(client_tick_context) => client_tick_context.material_loader,
            TickContext::Server(_server_tick_context) => {
                unimplemented!()
            }
            TickContext::Editor(editor_tick_context) => editor_tick_context.material_loader,
        }
    }

    pub fn client_textures(&self) -> &ClientTextureLoader {
        match self {
            TickContext::Client(client_tick_context) => client_tick_context.textures,
            TickContext::Server(_server_tick_context) => unimplemented!(),
            TickContext::Editor(editor_tick_context) => editor_tick_context.textures,
        }
    }

    pub fn cursor(&self) -> glam::Vec2 {
        match self {
            TickContext::Client(_client_tick_context) => todo!(),
            TickContext::Server(_server_tick_context) => todo!(),
            TickContext::Editor(editor_tick_context) => *editor_tick_context.cursor,
        }
    }

    pub fn fonts(&self) -> &FontLoader {
        match self {
            TickContext::Client(client_tick_context) => client_tick_context.fonts,
            TickContext::Server(_server_tick_context) => unimplemented!(),
            TickContext::Editor(editor_tick_context) => editor_tick_context.fonts,
        }
    }

    pub fn rapier_cursor(&self) -> glamx::Vec2 {
        match self {
            TickContext::Client(_client_tick_context) => todo!(),
            TickContext::Server(_server_tick_context) => todo!(),
            TickContext::Editor(editor_tick_context) => *editor_tick_context.rapier_cursor,
        }
    }

    pub fn camera_rect(&self) -> Rect {
        match self {
            TickContext::Client(client_tick_context) => *client_tick_context.camera_rect,
            TickContext::Server(_server_tick_context) => unimplemented!(),
            TickContext::Editor(editor_tick_context) => *editor_tick_context.camera_rect,
        }
    }

    pub fn add_normal_map_draw_command(
        &mut self,
        lighting_layer: u32,
        draw_layer: u32,
        normals_command: NormalsCommand,
    ) {
        match self {
            TickContext::Client(client_tick_context) => {
                client_tick_context.normal_map_draw_commands.add_command(
                    lighting_layer,
                    draw_layer,
                    normals_command,
                );
            }
            TickContext::Server(_server_tick_context) => unimplemented!(),
            TickContext::Editor(editor_tick_context) => {
                editor_tick_context.normal_map_draw_commands.add_command(
                    lighting_layer,
                    draw_layer,
                    normals_command,
                );
            }
        }
    }

    pub fn add_draw_command(&mut self, layer: u32, draw_command: DrawCommand) {
        match self {
            TickContext::Client(client_tick_context) => {
                client_tick_context
                    .draw_commands
                    .add_draw_command(layer, draw_command);
            }
            TickContext::Server(_server_tick_context) => unimplemented!(),
            TickContext::Editor(editor_tick_context) => {
                editor_tick_context
                    .draw_commands
                    .add_draw_command(layer, draw_command);
            }
        }
    }

    pub fn start(&self) -> web_time::Instant {
        match self {
            TickContext::Client(client_tick_context) => *client_tick_context.start,
            TickContext::Server(_server_tick_context) => todo!(),
            TickContext::Editor(_editor_tick_context) => todo!(),
        }
    }

    pub fn config(&self) -> &Config {
        match self {
            TickContext::Client(client_tick_context) => client_tick_context.graphics_config,
            TickContext::Server(server_tick_context) => server_tick_context.config,
            TickContext::Editor(editor_tick_context) => unimplemented!(),
        }
    }

    /// Send all clients on server
    pub fn send_network_packet(&mut self, packet: NetworkPacket) {
        match self {
            TickContext::Client(client_tick_context) => {
                client_tick_context.network_io.send_network_packet(packet);
            }
            TickContext::Server(server_tick_context) => {
                server_tick_context.network_io.send_all_clients(packet);
            }
            TickContext::Editor(_editor) => {}
        }
    }

    pub fn last_tick_duration(&self) -> web_time::Duration {
        match self {
            TickContext::Client(client_tick_context) => *client_tick_context.last_tick_duration,
            TickContext::Server(server_tick_context) => server_tick_context.last_tick_duration,
            TickContext::Editor(_) => todo!(),
        }
    }
}

fn round_to_nearest(x: i32, n: i32) -> i32 {
    if n == 0 {
        return x; // avoid division by zero
    }
    ((x + n / 2) / n) * n
}

#[derive(Clone)]
pub struct Prefabs {
    prefabs: HashMap<String, String>,
}

impl Prefabs {
    pub fn new() -> Self {
        Self {
            prefabs: HashMap::new(),
        }
    }
    pub fn get_prefab_data(&self, path: impl ToString) -> String {
        // this is all very silly
        let normalized_path = normalize_path(&PathBuf::from_str(&path.to_string()).unwrap());
        self.prefabs
            .get(&normalized_path.to_string_lossy().to_string())
            .unwrap()
            .clone()
    }

    pub fn load_prefab_data(&mut self, path: impl ToString, bytes: &[u8]) {
        let json_string = String::from_utf8(bytes.into()).unwrap();

        self.prefabs.insert(path.to_string(), json_string);
    }

    pub fn load_prefab_data_blocking(&mut self, path: impl ToString) {
        let data = read_to_string(path.to_string()).unwrap();
        self.prefabs.insert(path.to_string(), data);
    }
}

#[derive(Clone)]
/// Safe to clone because these are all handles
/// Assets is a terrible name because I wouldn't really consider some of these to be 'assets'
/// 'DynamicContent' might be a better name
pub struct Assets {
    pub sounds: SoundLoader,
    pub fonts: FontLoader,
    pub textures: ClientTextureLoader,
    pub prefabs: Prefabs,
    pub material_loader: MaterialLoader,
}

pub struct ServerAssets {
    pub textures: ServerTextureLoader,
    pub prefabs: Prefabs,
}

pub fn load_materials() -> MaterialLoader {
    let mut material_loader = MaterialLoader::new();

    let materials = include_dir!("materials");

    let glob = "*";

    for entry in materials.find(glob).unwrap() {
        // we only want to walk through directories
        if let Some(entry_directory) = entry.as_dir() {
            let material_meta: MaterialMeta = serde_json::from_str(
                entry_directory
                    .get_file(entry_directory.path().join("meta.json"))
                    .unwrap()
                    .contents_utf8()
                    .unwrap(),
            )
            .unwrap();

            let fragment_shader = entry_directory
                .get_file(entry_directory.path().join("fragment.glsl"))
                .unwrap()
                .contents_utf8()
                .unwrap()
                .to_string();
            let vertex_shader = entry_directory
                .get_file(entry_directory.path().join("vertex.glsl"))
                .unwrap()
                .contents_utf8()
                .unwrap()
                .to_string();

            material_loader.load(
                PathBuf::from("materials/").join(entry_directory.path()),
                material_meta.clone(),
                vertex_shader.clone(),
                fragment_shader.clone(),
            );
        }
    }

    material_loader
}

pub fn load_prefabs() -> Prefabs {
    let mut prefab_loader = Prefabs::new();

    let prefabs = include_dir!("prefabs");

    let glob = "**/*";

    for prefab in prefabs.find(glob).unwrap() {
        let path = prefab.path().to_path_buf();

        let prefab = match prefab.as_file() {
            Some(prefab) => prefab,
            None => continue,
        };

        let data = prefab.contents();

        if path.extension().unwrap() == "json" {
            prefab_loader.load_prefab_data(
                "prefabs/".to_string() + &path.to_string_lossy().to_string(),
                data,
            );
        }
    }

    prefab_loader
}

const ASSETS: Dir<'static> = include_dir!("assets");

/// This is incomplete and currently only load textures and prefabs
pub fn load_assets_server() -> ServerAssets {
    let mut textures = ServerTextureLoader::new();
    let prefabs = load_prefabs();

    let glob = "**/*";

    log::info!("Loading assets...");

    let mut asset_count = 0;

    for asset in ASSETS.find(glob).unwrap() {
        let path = PathBuf::from("assets/").join(asset.path().to_path_buf());

        let asset = match asset.as_file() {
            Some(asset) => asset,
            None => continue,
        };

        asset_count += 1;

        let data = asset.contents();

        if path.extension().is_none() {
            continue;
        }
        if path.extension().unwrap() == "png" {
            textures.load(path.clone(), data);
        }
    }

    log::info!("Finished loading {} assets", asset_count);

    ServerAssets { textures, prefabs }
}

pub async fn load_assets() -> Assets {
    let mut sounds = SoundLoader::new();
    let mut fonts = FontLoader::new();
    let mut textures = ClientTextureLoader::new();

    let prefabs = load_prefabs();
    let materials = load_materials();

    let glob = "**/*";

    log::info!("Loading assets...");

    let mut asset_count = 0;

    let asset_load_start = web_time::Instant::now();

    let mut asset_load_times: HashMap<String, f32> = Default::default();

    for asset in ASSETS.find(glob).unwrap() {
        let then = web_time::Instant::now();

        let path = PathBuf::from("assets/").join(asset.path().to_path_buf());

        let asset = match asset.as_file() {
            Some(asset) => asset,
            None => continue,
        };

        asset_count += 1;

        let data = asset.contents();

        log::debug!("{:?}", path);

        if path.extension().is_none() {
            continue;
        }

        if path.extension().unwrap() == "wav" {
            #[cfg(not(feature = "no-sound"))]
            sounds.load(path.clone(), data).await;

            #[cfg(feature = "no-sound")]
            {
                let silent = include_bytes!("../assets/sounds/debug_silent.wav");
                sounds.load(path.clone(), silent).await;
            }
        }

        if path.extension().unwrap() == "ogg" {
            #[cfg(not(feature = "no-sound"))]
            sounds.load(path.clone(), data).await;

            #[cfg(feature = "no-sound")]
            {
                let silent = include_bytes!("../assets/sounds/debug_silent.wav");
                sounds.load(path.clone(), silent).await;
            }
        }

        if path.extension().unwrap() == "png" {
            textures.load(path.clone(), data);
        }

        if path.extension().unwrap() == "ttf" {
            fonts.load(path.clone(), data);
        }

        asset_load_times.insert(
            path.to_str().unwrap().to_string(),
            then.elapsed().as_secs_f32(),
        );
    }

    log::info!(
        "Finished loading {} assets in {:?}",
        asset_count,
        asset_load_start.elapsed()
    );

    let asset_load_times_json = serde_json::to_string_pretty(&asset_load_times).unwrap();

    log::debug!("{}", asset_load_times_json);

    Assets {
        sounds,
        fonts,
        textures,
        prefabs,
        material_loader: materials,
    }
}

#[derive(From, Clone)]
pub enum TextureLoader<'a> {
    Client(&'a ClientTextureLoader),
    Server(&'a ServerTextureLoader),
}

impl<'a> TextureLoader<'a> {
    pub fn texture_size(&self, texture_path: &PathBuf) -> Vec2 {
        match self {
            TextureLoader::Client(client_texture_loader) => {
                client_texture_loader.get(texture_path).size()
            }
            TextureLoader::Server(server_texture_loader) => {
                let texture = server_texture_loader.get(texture_path);

                Vec2::new(texture.width() as f32, texture.height() as f32)
            }
        }
    }
}
#[derive(Debug)]
pub struct DrawTextureParameters {
    texture: PathBuf,
    position: Vec2,
    color: Color,
    params: DrawTextureParams,
}
#[derive(Debug, Default)]
pub struct SetCameraParameters {
    pub rect: Rect,
    pub render_target: Option<RenderTarget>,
}
#[derive(Debug)]
pub struct ClearBackgroundParameters {
    pub color: Color,
}

#[derive(Debug)]
pub struct DrawLineParameters {
    start: Vec2,
    end: Vec2,
    thickness: f32,
    color: Color,
}
#[derive(Debug)]
pub struct DrawRectangleParameters {
    pub position: Vec2,
    pub size: Vec2,
    pub offset: Option<Vec2>,
    pub rotation: Option<f32>,
    pub color: Option<Color>,
}
#[derive(Debug, Default)]
pub struct DrawTextParameters {
    pub text: String,
    pub position: Vec2,
    pub font_size: Option<u16>,
    pub color: Option<Color>,
    pub font: Option<PathBuf>,
    pub rotation: Option<f32>,
}
#[derive(Debug)]
pub struct UseMaterialParameters {
    material: Material,
}
#[derive(Debug)]
pub struct SetMaterialTextureParameters {
    material: Material,
    texture_name: String,
    texture: Texture2D,
}

#[derive(Debug)]
pub struct SetMaterialUniformParameters {
    material: Material,
    uniform_name: String,
    uniform: UniformType,
}

#[derive(Debug)]
pub enum UniformType {
    Float1(f32),
    Float2(Vec2),
    Float3(Vec3),
}

#[derive(Debug)]
pub struct DrawTextureDirectParameters {
    texture: Texture2D,
    position: Vec2,
    color: Color,
    params: DrawTextureParams,
}

#[derive(Debug, From)]
pub enum DrawCommand {
    DrawTexture(DrawTextureParameters),
    SetCamera(SetCameraParameters),
    ClearBackground(ClearBackgroundParameters),
    DrawRectangle(DrawRectangleParameters),
    ResetToDefaultCamera,
    DrawLine(DrawLineParameters),
    DrawText(DrawTextParameters),
    UseMaterial(UseMaterialParameters),
    UseDefaultMaterial,
    SetMaterialTexture(SetMaterialTextureParameters),
    SetMaterialUniform(SetMaterialUniformParameters),
    DrawTextureDirect(DrawTextureDirectParameters),
    Flush,
}

#[cfg(target_arch = "x86_64")]
pub fn log(message: &str) {
    println!("{message}");
}

#[cfg(target_arch = "wasm32")]
pub fn log(message: &str) {
    web_sys::console::log_1(&message.into());
}

pub fn macroquad_to_rapier(macroquad_coords: &macroquad::math::Vec2) -> glamx::Vec2 {
    // translate macroquad coords to rapier coords
    glamx::Vec2 {
        x: macroquad_coords.x,
        y: (macroquad_coords.y * -1.) + 720.,
    }
}

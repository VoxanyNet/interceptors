#version 100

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
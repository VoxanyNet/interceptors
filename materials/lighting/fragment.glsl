#version 100

precision lowp float;

//attributes from vertex shader
varying vec4 vColor;
varying vec2 vTexCoord;

//our texture samplers
uniform sampler2D Texture;   //diffuse map
uniform sampler2D u_lighting;   // lighting map(?)

void main() {

	vec4 DiffuseColor = texture2D(Texture, vTexCoord);
	vec3 LightColor = texture2D(u_lighting, vTexCoord).rgb;
	vec3 FinalColor = DiffuseColor.rgb * LightColor;

	gl_FragColor = vColor * vec4(FinalColor, DiffuseColor.a);
}
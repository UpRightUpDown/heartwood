//! The layouts of all types of nodes that this reader knows, in the order of their
//! numbers. See [`crate::layout`].

use crate::layout::Known;

#[rustfmt::skip]
pub const KNOWN: &[Known] = &[
    Known {
        kind: 10,
        name: "ASSEMBLY",
        layouts: &[
            (10004, "highest_node_id:d attributes:p attribute_chains:p list:p surface:p curve:p point:p key:p res_size:f res_linear:f ref_instance:p next:p previous:p state:u owner:p type:u sub_instance:p"),
            (30000, "highest_node_id:d attributes:p attribute_chains:p list:p surface:p curve:p point:p mesh:p polyline:p key:p res_size:f res_linear:f ref_instance:p next:p previous:p state:u owner:p type:u sub_instance:p"),
            (31001, "highest_node_id:d attributes:p attribute_chains:p list:p surface:p curve:p point:p mesh:p polyline:p key:p res_size:f res_linear:f ref_instance:p next:p previous:p state:u owner:p type:u sub_instance:p mesh_offset_data:p"),
        ],
    },
    Known {
        kind: 11,
        name: "INSTANCE",
        layouts: &[
            (10004, "node_id:d attributes:p type:u part:p transform:p assembly:p next_in_part:p prev_in_part:p next_of_part:p prev_of_part:p"),
        ],
    },
    Known {
        kind: 12,
        name: "BODY",
        layouts: &[
            (1012, "highest_node_id:d attributes:p attribute_chains:p surface:p curve:p point:p res_size:f res_linear:f key:p state:d ref_instance:p next:p previous:p body_type:d shell:p"),
            (4035, "highest_node_id:d attributes:p attribute_chains:p surface:p curve:p point:p res_size:f res_linear:f key:p state:d ref_instance:p next:p previous:p body_type:d shell:p unknown_1:f unknown_2:p unknown_3:p"),
            (5054, "highest_node_id:d attributes:p attribute_chains:p surface:p curve:p point:p res_size:f res_linear:f key:p state:d ref_instance:p next:p previous:p body_type:d shell:p boundary_surface:p boundary_curve:p boundary_point:p"),
            (9008, "highest_node_id:d attributes:p attribute_chains:p surface:p curve:p point:p key:p res_size:f res_linear:f ref_instance:p next:p previous:p state:u owner:p body_type:u shell:p boundary_surface:p boundary_curve:p boundary_point:p region:p edge:p vertex:p"),
            (10004, "highest_node_id:d attributes:p attribute_chains:p surface:p curve:p point:p key:p res_size:f res_linear:f ref_instance:p next:p previous:p state:u owner:p body_type:u nom_geom_state:u shell:p boundary_surface:p boundary_curve:p boundary_point:p region:p edge:p vertex:p"),
            (19008, "highest_node_id:d attributes:p attribute_chains:p surface:p curve:p point:p key:p res_size:f res_linear:f ref_instance:p next:p previous:p state:u owner:p body_type:u nom_geom_state:u shell:p boundary_surface:p boundary_curve:p boundary_point:p region:p edge:p vertex:p index_map_offset:d index_map:p node_id_index_map:p schema_embedding_map:p"),
            (25001, "highest_node_id:d attributes:p attribute_chains:p surface:p curve:p point:p key:p res_size:f res_linear:f ref_instance:p next:p previous:p state:u owner:p body_type:u nom_geom_state:u shell:p boundary_surface:p boundary_curve:p boundary_point:p region:p edge:p vertex:p index_map_offset:d index_map:p node_id_index_map:p schema_embedding_map:p child:p lowest_node_id:d"),
            (26105, "highest_node_id:d attributes:p attribute_chains:p surface:p curve:p point:p key:p res_size:f res_linear:f ref_instance:p next:p previous:p state:u owner:p body_type:u nom_geom_state:u shell:p boundary_surface:p boundary_curve:p boundary_point:p region:p edge:p vertex:p boundary_mesh:p index_map_offset:d index_map:p node_id_index_map:p schema_embedding_map:p child:p lowest_node_id:d"),
            (30000, "highest_node_id:d attributes:p attribute_chains:p surface:p curve:p point:p mesh:p polyline:p key:p res_size:f res_linear:f ref_instance:p next:p previous:p state:u owner:p body_type:u nom_geom_state:u shell:p boundary_surface:p boundary_curve:p boundary_point:p boundary_mesh:p boundary_polyline:p region:p edge:p vertex:p index_map_offset:d index_map:p node_id_index_map:p schema_embedding_map:p child:p lowest_node_id:d"),
            (31001, "highest_node_id:d attributes:p attribute_chains:p surface:p curve:p point:p mesh:p polyline:p key:p res_size:f res_linear:f ref_instance:p next:p previous:p state:u owner:p body_type:u nom_geom_state:u shell:p boundary_surface:p boundary_curve:p boundary_point:p boundary_mesh:p boundary_polyline:p region:p edge:p vertex:p index_map_offset:d index_map:p node_id_index_map:p schema_embedding_map:p child:p lowest_node_id:d mesh_offset_data:p"),
            (35102, "highest_node_id:d attributes:p attribute_chains:p lattice:p surface:p curve:p point:p mesh:p polyline:p key:p res_size:f res_linear:f ref_instance:p next:p previous:p state:u owner:p body_type:u nom_geom_state:u shell:p boundary_lattice:p boundary_surface:p boundary_curve:p boundary_point:p boundary_mesh:p boundary_polyline:p region:p edge:p vertex:p index_map_offset:d index_map:p node_id_index_map:p schema_embedding_map:p child:p lowest_node_id:d mesh_offset_data:p"),
        ],
    },
    Known {
        kind: 13,
        name: "SHELL",
        layouts: &[
            (1012, "node_id:d attributes:p body:p next:p face:p edge:p vertex:p surface:p curve:p point:p"),
            (5054, "node_id:d attributes:p body:p next:p face:p edge:p vertex:p"),
            (9008, "node_id:d attributes:p body:p next:p face:p edge:p vertex:p region:p front_face:p"),
        ],
    },
    Known {
        kind: 14,
        name: "FACE",
        layouts: &[
            (1012, "node_id:d attributes:p next:p previous:p loop:p shell:p surface:p sense:c"),
            (5054, "node_id:d attributes:p next:p previous:p loop:p shell:p surface:p sense:c tolerance:f next_on_surface:p previous_on_surface:p"),
            (9008, "node_id:d attributes:p tolerance:f next:p previous:p loop:p shell:p surface:p sense:c next_on_surface:p previous_on_surface:p next_front:p previous_front:p front_shell:p"),
        ],
    },
    Known {
        kind: 15,
        name: "LOOP",
        layouts: &[
            (1012, "node_id:d attributes:p fin:p face:p next:p"),
        ],
    },
    Known {
        kind: 16,
        name: "EDGE",
        layouts: &[
            (1012, "node_id:d attributes:p fin:p previous:p next:p curve:p"),
            (5054, "node_id:d attributes:p fin:p previous:p next:p curve:p tolerance:f next_on_curve:p previous_on_curve:p"),
            (9008, "node_id:d attributes:p tolerance:f fin:p previous:p next:p curve:p next_on_curve:p previous_on_curve:p owner:p"),
        ],
    },
    Known {
        kind: 17,
        name: "FIN",
        layouts: &[
            (1012, "loop:p forward:p backward:p vertex:p other:p edge:p"),
            (4035, "loop:p forward:p backward:p vertex:p other:p edge:p curve:p"),
            (9008, "loop:p forward:p backward:p vertex:p other:p edge:p curve:p next_at_vx:p sense:c"),
            (13006, "attributes:p loop:p forward:p backward:p vertex:p other:p edge:p curve:p next_at_vx:p sense:c"),
        ],
    },
    Known {
        kind: 18,
        name: "VERTEX",
        layouts: &[
            (1012, "node_id:d attributes:p fin:p previous:p next:p point:p"),
            (5054, "node_id:d attributes:p fin:p previous:p next:p point:p tolerance:f"),
            (9008, "node_id:d attributes:p fin:p previous:p next:p point:p tolerance:f owner:p"),
        ],
    },
    Known {
        kind: 19,
        name: "REGION",
        layouts: &[
            (9008, "node_id:d attributes:p body:p next:p previous:p shell:p type:c"),
            (25001, "node_id:d attributes:p body:p next:p previous:p shell:p type:c owner:p"),
            (35102, "node_id:d attributes:p body:p next:p previous:p shell:p frame:p type:c owner:p"),
        ],
    },
    Known {
        kind: 29,
        name: "POINT",
        layouts: &[
            (1012, "node_id:d attributes:p owner:p next:p previous:p pvec:v"),
        ],
    },
    Known {
        kind: 30,
        name: "LINE",
        layouts: &[
            (1012, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v direction:v"),
            (4035, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c tolerance:f pvec:v direction:v"),
            (5054, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v direction:v"),
        ],
    },
    Known {
        kind: 31,
        name: "CIRCLE",
        layouts: &[
            (1012, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c centre:v normal:v radius:f"),
            (3000, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c centre:v normal:v x_axis:v radius:f"),
            (4035, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c tolerance:f centre:v normal:v x_axis:v radius:f"),
            (5054, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c centre:v normal:v x_axis:v radius:f"),
        ],
    },
    Known {
        kind: 32,
        name: "ELLIPSE",
        layouts: &[
            (1012, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c centre:v normal:v x_axis:v major_radius:f minor_radius:f"),
            (4035, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c tolerance:f centre:v normal:v x_axis:v major_radius:f minor_radius:f"),
            (5054, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c centre:v normal:v x_axis:v major_radius:f minor_radius:f"),
        ],
    },
    Known {
        kind: 35,
        name: "old curve 35",
        layouts: &[
            (3000, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c a:p b:p"),
            (4035, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c tolerance:f a:p b:p"),
        ],
    },
    Known {
        kind: 38,
        name: "INTERSECTION",
        layouts: &[
            (1012, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c surface:p2 start:p end:p"),
            (3000, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c surface:p2 chart:p start:p end:p"),
            (4035, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c tolerance:f surface:p2 chart:p start:p end:p"),
            (5054, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c surface:p2 chart:p start:p end:p"),
            (30000, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c surface:p2 chart:p start:p end:p intersection_data:p"),
        ],
    },
    Known {
        kind: 40,
        name: "CHART",
        layouts: &[
            (4035, "base_parameter:f chart_count:d chordal_error:f angular_error:f parameter_error:f2 hvec:h*"),
            (9008, "base_parameter:f base_scale:f chart_count:d chordal_error:f angular_error:f parameter_error:f2 hvec:h*"),
        ],
    },
    Known {
        kind: 41,
        name: "LIMIT",
        layouts: &[
            (1012, "type:c hvec:h*"),
            (30000, "type:c term_use:c hvec:h*"),
        ],
    },
    Known {
        kind: 45,
        name: "BSPLINE_VERTICES",
        layouts: &[
            (13006, "vertices:f*"),
        ],
    },
    Known {
        kind: 48,
        name: "old surface 48",
        layouts: &[
            (3000, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c a:p b:p"),
        ],
    },
    Known {
        kind: 50,
        name: "PLANE",
        layouts: &[
            (1012, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v normal:v"),
            (3000, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v normal:v x_axis:v"),
        ],
    },
    Known {
        kind: 51,
        name: "CYLINDER",
        layouts: &[
            (1012, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v axis:v radius:f"),
            (3000, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v axis:v radius:f x_axis:v"),
        ],
    },
    Known {
        kind: 52,
        name: "CONE",
        layouts: &[
            (1012, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v axis:v radius:f sin_half_angle:f cos_half_angle:f"),
            (3000, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c pvec:v axis:v radius:f sin_half_angle:f cos_half_angle:f x_axis:v"),
        ],
    },
    Known {
        kind: 53,
        name: "SPHERE",
        layouts: &[
            (1012, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c centre:v radius:f"),
            (3000, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c centre:v radius:f axis:v x_axis:v"),
        ],
    },
    Known {
        kind: 54,
        name: "TORUS",
        layouts: &[
            (1012, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c centre:v axis:v major_radius:f minor_radius:f"),
            (3000, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c centre:v axis:v major_radius:f minor_radius:f x_axis:v"),
        ],
    },
    Known {
        kind: 56,
        name: "BLENDED_EDGE",
        layouts: &[
            (9008, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c blend_type:c surface:p2 spine:p range:f2 thumb_weight:f2 boundary:p2 start:p end:p"),
        ],
    },
    Known {
        kind: 59,
        name: "BLEND_BOUND",
        layouts: &[
            (9008, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c boundary:n blend:p"),
        ],
    },
    Known {
        kind: 60,
        name: "OFFSET_SURF",
        layouts: &[
            (13006, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c check:c true_offset:l surface:p offset:f scale:f"),
        ],
    },
    Known {
        kind: 61,
        name: "old surface 61",
        layouts: &[
            (3000, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c a:d b:d c:p"),
        ],
    },
    Known {
        kind: 67,
        name: "SWEPT_SURF",
        layouts: &[
            (13006, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c section:p sweep:v scale:f"),
        ],
    },
    Known {
        kind: 68,
        name: "SPUN_SURF",
        layouts: &[
            (13006, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c profile:p base:v axis:v start:v end:v start_param:f end_param:f x_axis:v scale:f"),
        ],
    },
    Known {
        kind: 69,
        name: "old surface 69",
        layouts: &[
            (3000, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c a:p b:p"),
        ],
    },
    Known {
        kind: 70,
        name: "LIST",
        layouts: &[
            (1012, "node_id:d owner:p next:p previous:p list_type:u list_length:d block_length:d size_of_entry:d list_block:p finger_block:p finger_index:d"),
            (9008, "node_id:d owner:p next:p previous:p list_type:u list_length:d block_length:d size_of_entry:d list_block:p finger_block:p finger_index:d notransmit:l"),
            (13006, "node_id:d owner:p next:p previous:p list_length:d block_length:d size_of_entry:d finger_block:p list_block:p"),
            (19008, "node_id:d list_type:u notransmit:l owner:p next:p previous:p block_length:d size_of_entry:d finger_index:d finger_block:p list_block:p"),
        ],
    },
    Known {
        kind: 74,
        name: "POINTER_LIS_BLOCK",
        layouts: &[
            (1012, "n_entries:d next_block:p entries:p*"),
            (19008, "n_entries:d index_map_offset:d next_block:p entries:p*"),
        ],
    },
    Known {
        kind: 79,
        name: "ATT_DEF_ID",
        layouts: &[
            (3000, "string:c*"),
        ],
    },
    Known {
        kind: 80,
        name: "ATTRIB_DEF",
        layouts: &[
            (1012, "identifier:p type_id:d actions:u8 legal_owners:l12 fields:u*"),
            (3000, "next:p type_id:d identifier:p actions:u8 legal_owners:l12 fields:u*"),
            (9008, "next:p identifier:p type_id:d actions:u8 legal_owners:l13 fields:u*"),
            (13006, "next:p identifier:p type_id:d actions:u8 field_names:p legal_owners:l14 fields:u*"),
            (35102, "next:p identifier:p type_id:d actions:u8 field_names:p legal_owners:l16 fields:u*"),
        ],
    },
    Known {
        kind: 81,
        name: "ATTRIBUTE",
        layouts: &[
            (1012, "node_id:d definition:p owner:p next:p previous:p next_of_type:p previous_of_type:p fields:p*"),
        ],
    },
    Known {
        kind: 82,
        name: "INT_VALUES",
        layouts: &[
            (9008, "values:d*"),
        ],
    },
    Known {
        kind: 83,
        name: "REAL_VALUES",
        layouts: &[
            (3000, "values:f*"),
        ],
    },
    Known {
        kind: 84,
        name: "CHAR_VALUES",
        layouts: &[
            (1012, "values:c*"),
        ],
    },
    Known {
        kind: 85,
        name: "POINT_VALUES",
        layouts: &[
            (13006, "values:v*"),
        ],
    },
    Known {
        kind: 86,
        name: "VECTOR_VALUES",
        layouts: &[
            (13006, "values:v*"),
        ],
    },
    Known {
        kind: 87,
        name: "AXIS_VALUES",
        layouts: &[
            (13006, "values:v*"),
        ],
    },
    Known {
        kind: 88,
        name: "TAG_VALUES",
        layouts: &[
            (13006, "values:d*"),
        ],
    },
    Known {
        kind: 89,
        name: "DIRECTION_VALUES",
        layouts: &[
            (13006, "values:v*"),
        ],
    },
    Known {
        kind: 90,
        name: "GROUP",
        layouts: &[
            (13006, "node_id:d attributes:p owner:p next:p previous:p type:u first_member:p"),
        ],
    },
    Known {
        kind: 91,
        name: "MEMBER_OF_GROUP",
        layouts: &[
            (13006, "dummy_node_id:d owning_group:p owner:p next:p previous:p next_member:p previous_member:p"),
        ],
    },
    Known {
        kind: 98,
        name: "UNICODE_VALUES",
        layouts: &[
            (13006, "values:w*"),
        ],
    },
    Known {
        kind: 100,
        name: "TRANSFORM",
        layouts: &[
            (10004, "node_id:d owner:p next:p previous:p rotation_matrix:f9 translation_vector:v scale:f flag:d perspective_vector:v"),
        ],
    },
    Known {
        kind: 102,
        name: "KEY",
        layouts: &[
            (1012, "string:c*"),
        ],
    },
    Known {
        kind: 120,
        name: "PE_SURF",
        layouts: &[
            (13006, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c type:c data:p tf:p internal_geom:p*"),
        ],
    },
    Known {
        kind: 124,
        name: "B_SURFACE",
        layouts: &[
            (13006, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c nurbs:p data:p"),
        ],
    },
    Known {
        kind: 125,
        name: "SURFACE_DATA",
        layouts: &[
            (13006, "original_uint:i original_vint:i extended_uint:i extended_vint:i self_int:u original_u_start:c original_u_end:c original_v_start:c original_v_end:c extended_u_start:c extended_u_end:c extended_v_start:c extended_v_end:c analytic_form_type:c swept_form_type:c spun_form_type:c blend_form_type:c analytic_form:p swept_form:p spun_form:p blend_form:p"),
        ],
    },
    Known {
        kind: 126,
        name: "NURBS_SURF",
        layouts: &[
            (13006, "u_periodic:l v_periodic:l u_degree:n v_degree:n n_u_vertices:d n_v_vertices:d u_knot_type:u v_knot_type:u n_u_knots:d n_v_knots:d rational:l u_closed:l v_closed:l surface_form:u vertex_dim:n bspline_vertices:p u_knot_mult:p v_knot_mult:p u_knots:p v_knots:p"),
        ],
    },
    Known {
        kind: 127,
        name: "KNOT_MULT",
        layouts: &[
            (13006, "mult:n*"),
        ],
    },
    Known {
        kind: 128,
        name: "KNOT_SET",
        layouts: &[
            (13006, "knots:f*"),
        ],
    },
    Known {
        kind: 130,
        name: "PE_CURVE",
        layouts: &[
            (13006, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c type:c data:p tf:p internal_geom:p*"),
        ],
    },
    Known {
        kind: 133,
        name: "TRIMMED_CURVE",
        layouts: &[
            (13006, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c basis_curve:p point_1:v point_2:v parm_1:f parm_2:f"),
        ],
    },
    Known {
        kind: 134,
        name: "B_CURVE",
        layouts: &[
            (13006, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c nurbs:p data:p"),
        ],
    },
    Known {
        kind: 135,
        name: "CURVE_DATA",
        layouts: &[
            (13006, "self_int:u analytic_form:p"),
        ],
    },
    Known {
        kind: 136,
        name: "NURBS_CURVE",
        layouts: &[
            (13006, "degree:n n_vertices:d vertex_dim:n n_knots:d knot_type:u periodic:l closed:l rational:l curve_form:u bspline_vertices:p knot_mult:p knots:p"),
        ],
    },
    Known {
        kind: 137,
        name: "SP_CURVE",
        layouts: &[
            (13006, "node_id:d attributes:p owner:p next:p previous:p geometric_owner:p sense:c surface:p b_curve:p original:p tolerance_to_original:f"),
        ],
    },
    Known {
        kind: 141,
        name: "GEOMETRIC_OWNER",
        layouts: &[
            (5059, "owner:p next:p previous:p shared_geometry:p"),
        ],
    },
    Known {
        kind: 163,
        name: "HELIX_CU_FORM",
        layouts: &[
            (13006, "axis_pt:v axis_dir:v hand:c turns:i pitch:f gap:f tol:f"),
        ],
    },
    Known {
        kind: 176,
        name: "PART_XMT_BLOCK",
        layouts: &[
            (13006, "n_entries:d index_map_offset:d index_map:p schema_embedding_map:p mesh_offset_data:p entries:p*"),
        ],
    },
    Known {
        kind: 184,
        name: "HELIX_SU_FORM",
        layouts: &[
            (13006, "axis_pt:v axis_dir:v point:v hand:c turns:i pitch:f tol:f"),
        ],
    },
];

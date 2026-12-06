// GENERATED CODE - DO NOT MODIFY BY HAND

part of 'plan.dart';

// **************************************************************************
// JsonSerializableGenerator
// **************************************************************************

_PlanLeg _$PlanLegFromJson(Map<String, dynamic> json) => _PlanLeg(
  type: json['type'] as String,
  from: planLatLngFromJson(json['from'] as Map<String, dynamic>),
  to: planLatLngFromJson(json['to'] as Map<String, dynamic>),
  geometry: json['geometry'] == null
      ? const <LatLng>[]
      : planGeometryFromJson(json['geometry'] as List?),
  toName: json['to_name'] as String?,
  fromName: json['from_name'] as String?,
  line: json['line'] as String?,
  mode: json['mode'] as String?,
  durationMin: (json['duration_min'] as num?)?.toDouble(),
  waitMin: (json['wait_min'] as num?)?.toDouble(),
  distanceMeters: (json['distance_m'] as num?)?.toDouble(),
  label: json['label'] as String?,
  fromId: json['from_id'] as String?,
  toId: json['to_id'] as String?,
  needsGeometry: json['needs_geometry'] as bool? ?? false,
);

Map<String, dynamic> _$PlanLegToJson(_PlanLeg instance) => <String, dynamic>{
  'type': instance.type,
  'from': planLatLngToJson(instance.from),
  'to': planLatLngToJson(instance.to),
  'geometry': planGeometryToJson(instance.geometry),
  'to_name': instance.toName,
  'from_name': instance.fromName,
  'line': instance.line,
  'mode': instance.mode,
  'duration_min': instance.durationMin,
  'wait_min': instance.waitMin,
  'distance_m': instance.distanceMeters,
  'label': instance.label,
  'from_id': instance.fromId,
  'to_id': instance.toId,
  'needs_geometry': instance.needsGeometry,
};

_PlanResponse _$PlanResponseFromJson(Map<String, dynamic> json) =>
    _PlanResponse(
      itineraries:
          (json['itineraries'] as List<dynamic>?)
              ?.map((e) => PlanItinerary.fromJson(e as Map<String, dynamic>))
              .toList() ??
          const <PlanItinerary>[],
      availableModes:
          (json['availableModes'] as List<dynamic>?)
              ?.map((e) => e as String)
              .toList() ??
          const <String>[],
      message: json['message'] as String?,
      error: json['error'] as String?,
    );

Map<String, dynamic> _$PlanResponseToJson(_PlanResponse instance) =>
    <String, dynamic>{
      'itineraries': instance.itineraries,
      'availableModes': instance.availableModes,
      'message': instance.message,
      'error': instance.error,
    };

_PlanItinerary _$PlanItineraryFromJson(Map<String, dynamic> json) =>
    _PlanItinerary(
      id: json['id'] as String,
      durationMin: (json['duration_min'] as num).toDouble(),
      durationS: (json['duration_s'] as num?)?.toDouble(),
      fareDinars: (json['fare_estimate_dinars'] as num?)?.toDouble(),
      gaps:
          (json['gaps'] as List<dynamic>?)
              ?.map((e) => e as Map<String, dynamic>)
              .toList() ??
          const <Map<String, dynamic>>[],
      geometryComplete: json['geometry_complete'] as bool? ?? false,
      legs:
          (json['legs'] as List<dynamic>?)
              ?.map((e) => PlanLeg.fromJson(e as Map<String, dynamic>))
              .toList() ??
          const <PlanLeg>[],
      modesUsed:
          (json['modes_used'] as List<dynamic>?)
              ?.map((e) => e as String)
              .toList() ??
          const <String>[],
      estimated: json['estimated'] as bool? ?? false,
      label: json['label'] as String?,
    );

Map<String, dynamic> _$PlanItineraryToJson(_PlanItinerary instance) =>
    <String, dynamic>{
      'id': instance.id,
      'duration_min': instance.durationMin,
      'duration_s': instance.durationS,
      'fare_estimate_dinars': instance.fareDinars,
      'gaps': instance.gaps,
      'geometry_complete': instance.geometryComplete,
      'legs': instance.legs,
      'modes_used': instance.modesUsed,
      'estimated': instance.estimated,
      'label': instance.label,
    };

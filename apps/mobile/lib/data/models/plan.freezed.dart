// GENERATED CODE - DO NOT MODIFY BY HAND
// coverage:ignore-file
// ignore_for_file: type=lint, type=warning, deprecated_member_use, deprecated_member_use_from_same_package
// ignore_for_file: unused_element, deprecated_member_use, deprecated_member_use_from_same_package, use_function_type_syntax_for_parameters, unnecessary_const, avoid_init_to_null, invalid_override_different_default_values_named, prefer_expression_function_bodies, annotate_overrides, invalid_annotation_target, unnecessary_question_mark

part of 'plan.dart';

// **************************************************************************
// FreezedGenerator
// **************************************************************************

// GENERATED CODE - DO NOT MODIFY BY HAND
// dart format off
T _$identity<T>(T value) => value;

/// @nodoc
mixin _$PlanLeg {

/// `walk` | `ride` | `taxi` | `transfer`.
 String get type;/// `{"lat": .., "lon": ..}` — leg origin.
@JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson) LatLng get from;/// `{"lat": .., "lon": ..}` — leg destination.
@JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson) LatLng get to;/// Ordered `[lat, lon]` real geometry, when the backend has it. Empty means
/// "no geometry" — the caller must NOT substitute a straight line across a
/// gap; see [PlanItinerary.geometryComplete].
@JsonKey(fromJson: planGeometryFromJson, toJson: planGeometryToJson) List<LatLng> get geometry;@JsonKey(name: 'to_name') String? get toName;@JsonKey(name: 'from_name') String? get fromName; String? get line; String? get mode;/// Backend duration in **minutes** for this leg. Present on `/route/plan`;
/// null only if the API omits it, in which case the UI must show unknown.
@JsonKey(name: 'duration_min') double? get durationMin;/// Backend first-booking wait in **minutes**, when the API provides one.
@JsonKey(name: 'wait_min') double? get waitMin;@JsonKey(name: 'distance_m') double? get distanceMeters; String? get label;@JsonKey(name: 'from_id') String? get fromId;@JsonKey(name: 'to_id') String? get toId;/// True when the backend flagged that geometry is missing for this leg.
@JsonKey(name: 'needs_geometry') bool get needsGeometry;
/// Create a copy of PlanLeg
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlanLegCopyWith<PlanLeg> get copyWith => _$PlanLegCopyWithImpl<PlanLeg>(this as PlanLeg, _$identity);

  /// Serializes this PlanLeg to a JSON map.
  Map<String, dynamic> toJson();


@override
bool operator ==(Object other) {
  final _this = this as PlanLeg;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is PlanLeg&&(identical(other.type, _this.type) || other.type == _this.type)&&(identical(other.from, _this.from) || other.from == _this.from)&&(identical(other.to, _this.to) || other.to == _this.to)&&const DeepCollectionEquality().equals(other.geometry, _this.geometry)&&(identical(other.toName, _this.toName) || other.toName == _this.toName)&&(identical(other.fromName, _this.fromName) || other.fromName == _this.fromName)&&(identical(other.line, _this.line) || other.line == _this.line)&&(identical(other.mode, _this.mode) || other.mode == _this.mode)&&(identical(other.durationMin, _this.durationMin) || other.durationMin == _this.durationMin)&&(identical(other.waitMin, _this.waitMin) || other.waitMin == _this.waitMin)&&(identical(other.distanceMeters, _this.distanceMeters) || other.distanceMeters == _this.distanceMeters)&&(identical(other.label, _this.label) || other.label == _this.label)&&(identical(other.fromId, _this.fromId) || other.fromId == _this.fromId)&&(identical(other.toId, _this.toId) || other.toId == _this.toId)&&(identical(other.needsGeometry, _this.needsGeometry) || other.needsGeometry == _this.needsGeometry));
}

@JsonKey(includeFromJson: false, includeToJson: false)
@override
int get hashCode {
  final _this = this as PlanLeg;
  return Object.hash(runtimeType,_this.type,_this.from,_this.to,const DeepCollectionEquality().hash(_this.geometry),_this.toName,_this.fromName,_this.line,_this.mode,_this.durationMin,_this.waitMin,_this.distanceMeters,_this.label,_this.fromId,_this.toId,_this.needsGeometry);
}

@override
String toString() {
  final _this = this as PlanLeg;
  return 'PlanLeg(type: ${_this.type}, from: ${_this.from}, to: ${_this.to}, geometry: ${_this.geometry}, toName: ${_this.toName}, fromName: ${_this.fromName}, line: ${_this.line}, mode: ${_this.mode}, durationMin: ${_this.durationMin}, waitMin: ${_this.waitMin}, distanceMeters: ${_this.distanceMeters}, label: ${_this.label}, fromId: ${_this.fromId}, toId: ${_this.toId}, needsGeometry: ${_this.needsGeometry})';
}


}

/// @nodoc
abstract mixin class $PlanLegCopyWith<$Res>  {
  factory $PlanLegCopyWith(PlanLeg value, $Res Function(PlanLeg) _then) = _$PlanLegCopyWithImpl;
@useResult
$Res call({
 String type,@JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson) LatLng from,@JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson) LatLng to,@JsonKey(fromJson: planGeometryFromJson, toJson: planGeometryToJson) List<LatLng> geometry,@JsonKey(name: 'to_name') String? toName,@JsonKey(name: 'from_name') String? fromName, String? line, String? mode,@JsonKey(name: 'duration_min') double? durationMin,@JsonKey(name: 'wait_min') double? waitMin,@JsonKey(name: 'distance_m') double? distanceMeters, String? label,@JsonKey(name: 'from_id') String? fromId,@JsonKey(name: 'to_id') String? toId,@JsonKey(name: 'needs_geometry') bool needsGeometry
});




}
/// @nodoc
class _$PlanLegCopyWithImpl<$Res>
    implements $PlanLegCopyWith<$Res> {
  _$PlanLegCopyWithImpl(this._self, this._then);

  final PlanLeg _self;
  final $Res Function(PlanLeg) _then;

/// Create a copy of PlanLeg
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? type = null,Object? from = null,Object? to = null,Object? geometry = null,Object? toName = freezed,Object? fromName = freezed,Object? line = freezed,Object? mode = freezed,Object? durationMin = freezed,Object? waitMin = freezed,Object? distanceMeters = freezed,Object? label = freezed,Object? fromId = freezed,Object? toId = freezed,Object? needsGeometry = null,}) {
  return _then(PlanLeg(
type: null == type ? _self.type : type // ignore: cast_nullable_to_non_nullable
as String,from: null == from ? _self.from : from // ignore: cast_nullable_to_non_nullable
as LatLng,to: null == to ? _self.to : to // ignore: cast_nullable_to_non_nullable
as LatLng,geometry: null == geometry ? _self.geometry : geometry // ignore: cast_nullable_to_non_nullable
as List<LatLng>,toName: freezed == toName ? _self.toName : toName // ignore: cast_nullable_to_non_nullable
as String?,fromName: freezed == fromName ? _self.fromName : fromName // ignore: cast_nullable_to_non_nullable
as String?,line: freezed == line ? _self.line : line // ignore: cast_nullable_to_non_nullable
as String?,mode: freezed == mode ? _self.mode : mode // ignore: cast_nullable_to_non_nullable
as String?,durationMin: freezed == durationMin ? _self.durationMin : durationMin // ignore: cast_nullable_to_non_nullable
as double?,waitMin: freezed == waitMin ? _self.waitMin : waitMin // ignore: cast_nullable_to_non_nullable
as double?,distanceMeters: freezed == distanceMeters ? _self.distanceMeters : distanceMeters // ignore: cast_nullable_to_non_nullable
as double?,label: freezed == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String?,fromId: freezed == fromId ? _self.fromId : fromId // ignore: cast_nullable_to_non_nullable
as String?,toId: freezed == toId ? _self.toId : toId // ignore: cast_nullable_to_non_nullable
as String?,needsGeometry: null == needsGeometry ? _self.needsGeometry : needsGeometry // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}

}


/// Adds pattern-matching-related methods to [PlanLeg].
extension PlanLegPatterns on PlanLeg {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _PlanLeg value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _PlanLeg() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _PlanLeg value)  $default,){
final _that = this;
switch (_that) {
case _PlanLeg():
return $default(_that);case _:
  throw StateError('Unexpected subclass');

}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _PlanLeg value)?  $default,){
final _that = this;
switch (_that) {
case _PlanLeg() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String type, @JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson)  LatLng from, @JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson)  LatLng to, @JsonKey(fromJson: planGeometryFromJson, toJson: planGeometryToJson)  List<LatLng> geometry, @JsonKey(name: 'to_name')  String? toName, @JsonKey(name: 'from_name')  String? fromName,  String? line,  String? mode, @JsonKey(name: 'duration_min')  double? durationMin, @JsonKey(name: 'wait_min')  double? waitMin, @JsonKey(name: 'distance_m')  double? distanceMeters,  String? label, @JsonKey(name: 'from_id')  String? fromId, @JsonKey(name: 'to_id')  String? toId, @JsonKey(name: 'needs_geometry')  bool needsGeometry)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _PlanLeg() when $default != null:
return $default(_that.type,_that.from,_that.to,_that.geometry,_that.toName,_that.fromName,_that.line,_that.mode,_that.durationMin,_that.waitMin,_that.distanceMeters,_that.label,_that.fromId,_that.toId,_that.needsGeometry);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String type, @JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson)  LatLng from, @JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson)  LatLng to, @JsonKey(fromJson: planGeometryFromJson, toJson: planGeometryToJson)  List<LatLng> geometry, @JsonKey(name: 'to_name')  String? toName, @JsonKey(name: 'from_name')  String? fromName,  String? line,  String? mode, @JsonKey(name: 'duration_min')  double? durationMin, @JsonKey(name: 'wait_min')  double? waitMin, @JsonKey(name: 'distance_m')  double? distanceMeters,  String? label, @JsonKey(name: 'from_id')  String? fromId, @JsonKey(name: 'to_id')  String? toId, @JsonKey(name: 'needs_geometry')  bool needsGeometry)  $default,) {final _that = this;
switch (_that) {
case _PlanLeg():
return $default(_that.type,_that.from,_that.to,_that.geometry,_that.toName,_that.fromName,_that.line,_that.mode,_that.durationMin,_that.waitMin,_that.distanceMeters,_that.label,_that.fromId,_that.toId,_that.needsGeometry);case _:
  throw StateError('Unexpected subclass');

}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String type, @JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson)  LatLng from, @JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson)  LatLng to, @JsonKey(fromJson: planGeometryFromJson, toJson: planGeometryToJson)  List<LatLng> geometry, @JsonKey(name: 'to_name')  String? toName, @JsonKey(name: 'from_name')  String? fromName,  String? line,  String? mode, @JsonKey(name: 'duration_min')  double? durationMin, @JsonKey(name: 'wait_min')  double? waitMin, @JsonKey(name: 'distance_m')  double? distanceMeters,  String? label, @JsonKey(name: 'from_id')  String? fromId, @JsonKey(name: 'to_id')  String? toId, @JsonKey(name: 'needs_geometry')  bool needsGeometry)?  $default,) {final _that = this;
switch (_that) {
case _PlanLeg() when $default != null:
return $default(_that.type,_that.from,_that.to,_that.geometry,_that.toName,_that.fromName,_that.line,_that.mode,_that.durationMin,_that.waitMin,_that.distanceMeters,_that.label,_that.fromId,_that.toId,_that.needsGeometry);case _:
  return null;

}
}

}

/// @nodoc
@JsonSerializable()

class _PlanLeg extends PlanLeg {
  const _PlanLeg({required this.type, @JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson) required this.from, @JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson) required this.to, @JsonKey(fromJson: planGeometryFromJson, toJson: planGeometryToJson)  List<LatLng> geometry = const <LatLng>[], @JsonKey(name: 'to_name') this.toName, @JsonKey(name: 'from_name') this.fromName, this.line, this.mode, @JsonKey(name: 'duration_min') this.durationMin, @JsonKey(name: 'wait_min') this.waitMin, @JsonKey(name: 'distance_m') this.distanceMeters, this.label, @JsonKey(name: 'from_id') this.fromId, @JsonKey(name: 'to_id') this.toId, @JsonKey(name: 'needs_geometry') this.needsGeometry = false}): _geometry = geometry,super._();
  factory _PlanLeg.fromJson(Map<String, dynamic> json) => _$PlanLegFromJson(json);

/// `walk` | `ride` | `taxi` | `transfer`.
@override final  String type;
/// `{"lat": .., "lon": ..}` — leg origin.
@override@JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson) final  LatLng from;
/// `{"lat": .., "lon": ..}` — leg destination.
@override@JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson) final  LatLng to;
/// Ordered `[lat, lon]` real geometry, when the backend has it. Empty means
/// "no geometry" — the caller must NOT substitute a straight line across a
/// gap; see [PlanItinerary.geometryComplete].
 final  List<LatLng> _geometry;
/// Ordered `[lat, lon]` real geometry, when the backend has it. Empty means
/// "no geometry" — the caller must NOT substitute a straight line across a
/// gap; see [PlanItinerary.geometryComplete].
@override@JsonKey(fromJson: planGeometryFromJson, toJson: planGeometryToJson) List<LatLng> get geometry {
  if (_geometry is EqualUnmodifiableListView) return _geometry;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_geometry);
}

@override@JsonKey(name: 'to_name') final  String? toName;
@override@JsonKey(name: 'from_name') final  String? fromName;
@override final  String? line;
@override final  String? mode;
/// Backend duration in **minutes** for this leg. Present on `/route/plan`;
/// null only if the API omits it, in which case the UI must show unknown.
@override@JsonKey(name: 'duration_min') final  double? durationMin;
/// Backend first-booking wait in **minutes**, when the API provides one.
@override@JsonKey(name: 'wait_min') final  double? waitMin;
@override@JsonKey(name: 'distance_m') final  double? distanceMeters;
@override final  String? label;
@override@JsonKey(name: 'from_id') final  String? fromId;
@override@JsonKey(name: 'to_id') final  String? toId;
/// True when the backend flagged that geometry is missing for this leg.
@override@JsonKey(name: 'needs_geometry') final  bool needsGeometry;

/// Create a copy of PlanLeg
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$PlanLegCopyWith<_PlanLeg> get copyWith => __$PlanLegCopyWithImpl<_PlanLeg>(this, _$identity);

@override
Map<String, dynamic> toJson() {
  return _$PlanLegToJson(this, );
}

@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _PlanLeg&&(identical(other.type, type) || other.type == type)&&(identical(other.from, from) || other.from == from)&&(identical(other.to, to) || other.to == to)&&const DeepCollectionEquality().equals(other.geometry, _geometry)&&(identical(other.toName, toName) || other.toName == toName)&&(identical(other.fromName, fromName) || other.fromName == fromName)&&(identical(other.line, line) || other.line == line)&&(identical(other.mode, mode) || other.mode == mode)&&(identical(other.durationMin, durationMin) || other.durationMin == durationMin)&&(identical(other.waitMin, waitMin) || other.waitMin == waitMin)&&(identical(other.distanceMeters, distanceMeters) || other.distanceMeters == distanceMeters)&&(identical(other.label, label) || other.label == label)&&(identical(other.fromId, fromId) || other.fromId == fromId)&&(identical(other.toId, toId) || other.toId == toId)&&(identical(other.needsGeometry, needsGeometry) || other.needsGeometry == needsGeometry));
}

@JsonKey(includeFromJson: false, includeToJson: false)
@override
int get hashCode {
    return Object.hash(runtimeType,type,from,to,const DeepCollectionEquality().hash(_geometry),toName,fromName,line,mode,durationMin,waitMin,distanceMeters,label,fromId,toId,needsGeometry);
}

@override
String toString() {
    return 'PlanLeg(type: $type, from: $from, to: $to, geometry: $geometry, toName: $toName, fromName: $fromName, line: $line, mode: $mode, durationMin: $durationMin, waitMin: $waitMin, distanceMeters: $distanceMeters, label: $label, fromId: $fromId, toId: $toId, needsGeometry: $needsGeometry)';
}


}

/// @nodoc
abstract mixin class _$PlanLegCopyWith<$Res> implements $PlanLegCopyWith<$Res> {
  factory _$PlanLegCopyWith(_PlanLeg value, $Res Function(_PlanLeg) _then) = __$PlanLegCopyWithImpl;
@override @useResult
$Res call({
 String type,@JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson) LatLng from,@JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson) LatLng to,@JsonKey(fromJson: planGeometryFromJson, toJson: planGeometryToJson) List<LatLng> geometry,@JsonKey(name: 'to_name') String? toName,@JsonKey(name: 'from_name') String? fromName, String? line, String? mode,@JsonKey(name: 'duration_min') double? durationMin,@JsonKey(name: 'wait_min') double? waitMin,@JsonKey(name: 'distance_m') double? distanceMeters, String? label,@JsonKey(name: 'from_id') String? fromId,@JsonKey(name: 'to_id') String? toId,@JsonKey(name: 'needs_geometry') bool needsGeometry
});




}
/// @nodoc
class __$PlanLegCopyWithImpl<$Res>
    implements _$PlanLegCopyWith<$Res> {
  __$PlanLegCopyWithImpl(this._self, this._then);

  final _PlanLeg _self;
  final $Res Function(_PlanLeg) _then;

/// Create a copy of PlanLeg
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? type = null,Object? from = null,Object? to = null,Object? geometry = null,Object? toName = freezed,Object? fromName = freezed,Object? line = freezed,Object? mode = freezed,Object? durationMin = freezed,Object? waitMin = freezed,Object? distanceMeters = freezed,Object? label = freezed,Object? fromId = freezed,Object? toId = freezed,Object? needsGeometry = null,}) {
  return _then(_PlanLeg(
type: null == type ? _self.type : type // ignore: cast_nullable_to_non_nullable
as String,from: null == from ? _self.from : from // ignore: cast_nullable_to_non_nullable
as LatLng,to: null == to ? _self.to : to // ignore: cast_nullable_to_non_nullable
as LatLng,geometry: null == geometry ? _self._geometry : geometry // ignore: cast_nullable_to_non_nullable
as List<LatLng>,toName: freezed == toName ? _self.toName : toName // ignore: cast_nullable_to_non_nullable
as String?,fromName: freezed == fromName ? _self.fromName : fromName // ignore: cast_nullable_to_non_nullable
as String?,line: freezed == line ? _self.line : line // ignore: cast_nullable_to_non_nullable
as String?,mode: freezed == mode ? _self.mode : mode // ignore: cast_nullable_to_non_nullable
as String?,durationMin: freezed == durationMin ? _self.durationMin : durationMin // ignore: cast_nullable_to_non_nullable
as double?,waitMin: freezed == waitMin ? _self.waitMin : waitMin // ignore: cast_nullable_to_non_nullable
as double?,distanceMeters: freezed == distanceMeters ? _self.distanceMeters : distanceMeters // ignore: cast_nullable_to_non_nullable
as double?,label: freezed == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String?,fromId: freezed == fromId ? _self.fromId : fromId // ignore: cast_nullable_to_non_nullable
as String?,toId: freezed == toId ? _self.toId : toId // ignore: cast_nullable_to_non_nullable
as String?,needsGeometry: null == needsGeometry ? _self.needsGeometry : needsGeometry // ignore: cast_nullable_to_non_nullable
as bool,
  ));
}


}


/// @nodoc
mixin _$PlanResponse {

 List<PlanItinerary> get itineraries; List<String> get availableModes; String? get message; String? get error;
/// Create a copy of PlanResponse
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlanResponseCopyWith<PlanResponse> get copyWith => _$PlanResponseCopyWithImpl<PlanResponse>(this as PlanResponse, _$identity);

  /// Serializes this PlanResponse to a JSON map.
  Map<String, dynamic> toJson();


@override
bool operator ==(Object other) {
  final _this = this as PlanResponse;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is PlanResponse&&const DeepCollectionEquality().equals(other.itineraries, _this.itineraries)&&const DeepCollectionEquality().equals(other.availableModes, _this.availableModes)&&(identical(other.message, _this.message) || other.message == _this.message)&&(identical(other.error, _this.error) || other.error == _this.error));
}

@JsonKey(includeFromJson: false, includeToJson: false)
@override
int get hashCode {
  final _this = this as PlanResponse;
  return Object.hash(runtimeType,const DeepCollectionEquality().hash(_this.itineraries),const DeepCollectionEquality().hash(_this.availableModes),_this.message,_this.error);
}

@override
String toString() {
  final _this = this as PlanResponse;
  return 'PlanResponse(itineraries: ${_this.itineraries}, availableModes: ${_this.availableModes}, message: ${_this.message}, error: ${_this.error})';
}


}

/// @nodoc
abstract mixin class $PlanResponseCopyWith<$Res>  {
  factory $PlanResponseCopyWith(PlanResponse value, $Res Function(PlanResponse) _then) = _$PlanResponseCopyWithImpl;
@useResult
$Res call({
 List<PlanItinerary> itineraries, List<String> availableModes, String? message, String? error
});




}
/// @nodoc
class _$PlanResponseCopyWithImpl<$Res>
    implements $PlanResponseCopyWith<$Res> {
  _$PlanResponseCopyWithImpl(this._self, this._then);

  final PlanResponse _self;
  final $Res Function(PlanResponse) _then;

/// Create a copy of PlanResponse
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? itineraries = null,Object? availableModes = null,Object? message = freezed,Object? error = freezed,}) {
  return _then(PlanResponse(
itineraries: null == itineraries ? _self.itineraries : itineraries // ignore: cast_nullable_to_non_nullable
as List<PlanItinerary>,availableModes: null == availableModes ? _self.availableModes : availableModes // ignore: cast_nullable_to_non_nullable
as List<String>,message: freezed == message ? _self.message : message // ignore: cast_nullable_to_non_nullable
as String?,error: freezed == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

}


/// Adds pattern-matching-related methods to [PlanResponse].
extension PlanResponsePatterns on PlanResponse {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _PlanResponse value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _PlanResponse() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _PlanResponse value)  $default,){
final _that = this;
switch (_that) {
case _PlanResponse():
return $default(_that);case _:
  throw StateError('Unexpected subclass');

}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _PlanResponse value)?  $default,){
final _that = this;
switch (_that) {
case _PlanResponse() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( List<PlanItinerary> itineraries,  List<String> availableModes,  String? message,  String? error)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _PlanResponse() when $default != null:
return $default(_that.itineraries,_that.availableModes,_that.message,_that.error);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( List<PlanItinerary> itineraries,  List<String> availableModes,  String? message,  String? error)  $default,) {final _that = this;
switch (_that) {
case _PlanResponse():
return $default(_that.itineraries,_that.availableModes,_that.message,_that.error);case _:
  throw StateError('Unexpected subclass');

}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( List<PlanItinerary> itineraries,  List<String> availableModes,  String? message,  String? error)?  $default,) {final _that = this;
switch (_that) {
case _PlanResponse() when $default != null:
return $default(_that.itineraries,_that.availableModes,_that.message,_that.error);case _:
  return null;

}
}

}

/// @nodoc
@JsonSerializable()

class _PlanResponse extends PlanResponse {
  const _PlanResponse({ List<PlanItinerary> itineraries = const <PlanItinerary>[],  List<String> availableModes = const <String>[], this.message, this.error}): _itineraries = itineraries,_availableModes = availableModes,super._();
  factory _PlanResponse.fromJson(Map<String, dynamic> json) => _$PlanResponseFromJson(json);

 final  List<PlanItinerary> _itineraries;
@override@JsonKey() List<PlanItinerary> get itineraries {
  if (_itineraries is EqualUnmodifiableListView) return _itineraries;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_itineraries);
}

 final  List<String> _availableModes;
@override@JsonKey() List<String> get availableModes {
  if (_availableModes is EqualUnmodifiableListView) return _availableModes;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_availableModes);
}

@override final  String? message;
@override final  String? error;

/// Create a copy of PlanResponse
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$PlanResponseCopyWith<_PlanResponse> get copyWith => __$PlanResponseCopyWithImpl<_PlanResponse>(this, _$identity);

@override
Map<String, dynamic> toJson() {
  return _$PlanResponseToJson(this, );
}

@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _PlanResponse&&const DeepCollectionEquality().equals(other.itineraries, _itineraries)&&const DeepCollectionEquality().equals(other.availableModes, _availableModes)&&(identical(other.message, message) || other.message == message)&&(identical(other.error, error) || other.error == error));
}

@JsonKey(includeFromJson: false, includeToJson: false)
@override
int get hashCode {
    return Object.hash(runtimeType,const DeepCollectionEquality().hash(_itineraries),const DeepCollectionEquality().hash(_availableModes),message,error);
}

@override
String toString() {
    return 'PlanResponse(itineraries: $itineraries, availableModes: $availableModes, message: $message, error: $error)';
}


}

/// @nodoc
abstract mixin class _$PlanResponseCopyWith<$Res> implements $PlanResponseCopyWith<$Res> {
  factory _$PlanResponseCopyWith(_PlanResponse value, $Res Function(_PlanResponse) _then) = __$PlanResponseCopyWithImpl;
@override @useResult
$Res call({
 List<PlanItinerary> itineraries, List<String> availableModes, String? message, String? error
});




}
/// @nodoc
class __$PlanResponseCopyWithImpl<$Res>
    implements _$PlanResponseCopyWith<$Res> {
  __$PlanResponseCopyWithImpl(this._self, this._then);

  final _PlanResponse _self;
  final $Res Function(_PlanResponse) _then;

/// Create a copy of PlanResponse
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? itineraries = null,Object? availableModes = null,Object? message = freezed,Object? error = freezed,}) {
  return _then(_PlanResponse(
itineraries: null == itineraries ? _self._itineraries : itineraries // ignore: cast_nullable_to_non_nullable
as List<PlanItinerary>,availableModes: null == availableModes ? _self._availableModes : availableModes // ignore: cast_nullable_to_non_nullable
as List<String>,message: freezed == message ? _self.message : message // ignore: cast_nullable_to_non_nullable
as String?,error: freezed == error ? _self.error : error // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}


/// @nodoc
mixin _$PlanItinerary {

 String get id;@JsonKey(name: 'duration_min') double get durationMin;@JsonKey(name: 'duration_s') double? get durationS;@JsonKey(name: 'fare_estimate_dinars') double? get fareDinars;/// Per-leg geometry gaps (informational). The authoritative completeness
/// flag is [geometryComplete].
 List<Map<String, dynamic>> get gaps;@JsonKey(name: 'geometry_complete') bool get geometryComplete; List<PlanLeg> get legs;@JsonKey(name: 'modes_used') List<String> get modesUsed; bool get estimated; String? get label;
/// Create a copy of PlanItinerary
/// with the given fields replaced by the non-null parameter values.
@JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
$PlanItineraryCopyWith<PlanItinerary> get copyWith => _$PlanItineraryCopyWithImpl<PlanItinerary>(this as PlanItinerary, _$identity);

  /// Serializes this PlanItinerary to a JSON map.
  Map<String, dynamic> toJson();


@override
bool operator ==(Object other) {
  final _this = this as PlanItinerary;
  return identical(this, other) || (other.runtimeType == runtimeType&&other is PlanItinerary&&(identical(other.id, _this.id) || other.id == _this.id)&&(identical(other.durationMin, _this.durationMin) || other.durationMin == _this.durationMin)&&(identical(other.durationS, _this.durationS) || other.durationS == _this.durationS)&&(identical(other.fareDinars, _this.fareDinars) || other.fareDinars == _this.fareDinars)&&const DeepCollectionEquality().equals(other.gaps, _this.gaps)&&(identical(other.geometryComplete, _this.geometryComplete) || other.geometryComplete == _this.geometryComplete)&&const DeepCollectionEquality().equals(other.legs, _this.legs)&&const DeepCollectionEquality().equals(other.modesUsed, _this.modesUsed)&&(identical(other.estimated, _this.estimated) || other.estimated == _this.estimated)&&(identical(other.label, _this.label) || other.label == _this.label));
}

@JsonKey(includeFromJson: false, includeToJson: false)
@override
int get hashCode {
  final _this = this as PlanItinerary;
  return Object.hash(runtimeType,_this.id,_this.durationMin,_this.durationS,_this.fareDinars,const DeepCollectionEquality().hash(_this.gaps),_this.geometryComplete,const DeepCollectionEquality().hash(_this.legs),const DeepCollectionEquality().hash(_this.modesUsed),_this.estimated,_this.label);
}

@override
String toString() {
  final _this = this as PlanItinerary;
  return 'PlanItinerary(id: ${_this.id}, durationMin: ${_this.durationMin}, durationS: ${_this.durationS}, fareDinars: ${_this.fareDinars}, gaps: ${_this.gaps}, geometryComplete: ${_this.geometryComplete}, legs: ${_this.legs}, modesUsed: ${_this.modesUsed}, estimated: ${_this.estimated}, label: ${_this.label})';
}


}

/// @nodoc
abstract mixin class $PlanItineraryCopyWith<$Res>  {
  factory $PlanItineraryCopyWith(PlanItinerary value, $Res Function(PlanItinerary) _then) = _$PlanItineraryCopyWithImpl;
@useResult
$Res call({
 String id,@JsonKey(name: 'duration_min') double durationMin,@JsonKey(name: 'duration_s') double? durationS,@JsonKey(name: 'fare_estimate_dinars') double? fareDinars, List<Map<String, dynamic>> gaps,@JsonKey(name: 'geometry_complete') bool geometryComplete, List<PlanLeg> legs,@JsonKey(name: 'modes_used') List<String> modesUsed, bool estimated, String? label
});




}
/// @nodoc
class _$PlanItineraryCopyWithImpl<$Res>
    implements $PlanItineraryCopyWith<$Res> {
  _$PlanItineraryCopyWithImpl(this._self, this._then);

  final PlanItinerary _self;
  final $Res Function(PlanItinerary) _then;

/// Create a copy of PlanItinerary
/// with the given fields replaced by the non-null parameter values.
@pragma('vm:prefer-inline') @override $Res call({Object? id = null,Object? durationMin = null,Object? durationS = freezed,Object? fareDinars = freezed,Object? gaps = null,Object? geometryComplete = null,Object? legs = null,Object? modesUsed = null,Object? estimated = null,Object? label = freezed,}) {
  return _then(PlanItinerary(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,durationMin: null == durationMin ? _self.durationMin : durationMin // ignore: cast_nullable_to_non_nullable
as double,durationS: freezed == durationS ? _self.durationS : durationS // ignore: cast_nullable_to_non_nullable
as double?,fareDinars: freezed == fareDinars ? _self.fareDinars : fareDinars // ignore: cast_nullable_to_non_nullable
as double?,gaps: null == gaps ? _self.gaps : gaps // ignore: cast_nullable_to_non_nullable
as List<Map<String, dynamic>>,geometryComplete: null == geometryComplete ? _self.geometryComplete : geometryComplete // ignore: cast_nullable_to_non_nullable
as bool,legs: null == legs ? _self.legs : legs // ignore: cast_nullable_to_non_nullable
as List<PlanLeg>,modesUsed: null == modesUsed ? _self.modesUsed : modesUsed // ignore: cast_nullable_to_non_nullable
as List<String>,estimated: null == estimated ? _self.estimated : estimated // ignore: cast_nullable_to_non_nullable
as bool,label: freezed == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}

}


/// Adds pattern-matching-related methods to [PlanItinerary].
extension PlanItineraryPatterns on PlanItinerary {
/// A variant of `map` that fallback to returning `orElse`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeMap<TResult extends Object?>(TResult Function( _PlanItinerary value)?  $default,{required TResult orElse(),}){
final _that = this;
switch (_that) {
case _PlanItinerary() when $default != null:
return $default(_that);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// Callbacks receives the raw object, upcasted.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case final Subclass2 value:
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult map<TResult extends Object?>(TResult Function( _PlanItinerary value)  $default,){
final _that = this;
switch (_that) {
case _PlanItinerary():
return $default(_that);case _:
  throw StateError('Unexpected subclass');

}
}
/// A variant of `map` that fallback to returning `null`.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case final Subclass value:
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? mapOrNull<TResult extends Object?>(TResult? Function( _PlanItinerary value)?  $default,){
final _that = this;
switch (_that) {
case _PlanItinerary() when $default != null:
return $default(_that);case _:
  return null;

}
}
/// A variant of `when` that fallback to an `orElse` callback.
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return orElse();
/// }
/// ```

@optionalTypeArgs TResult maybeWhen<TResult extends Object?>(TResult Function( String id, @JsonKey(name: 'duration_min')  double durationMin, @JsonKey(name: 'duration_s')  double? durationS, @JsonKey(name: 'fare_estimate_dinars')  double? fareDinars,  List<Map<String, dynamic>> gaps, @JsonKey(name: 'geometry_complete')  bool geometryComplete,  List<PlanLeg> legs, @JsonKey(name: 'modes_used')  List<String> modesUsed,  bool estimated,  String? label)?  $default,{required TResult orElse(),}) {final _that = this;
switch (_that) {
case _PlanItinerary() when $default != null:
return $default(_that.id,_that.durationMin,_that.durationS,_that.fareDinars,_that.gaps,_that.geometryComplete,_that.legs,_that.modesUsed,_that.estimated,_that.label);case _:
  return orElse();

}
}
/// A `switch`-like method, using callbacks.
///
/// As opposed to `map`, this offers destructuring.
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case Subclass2(:final field2):
///     return ...;
/// }
/// ```

@optionalTypeArgs TResult when<TResult extends Object?>(TResult Function( String id, @JsonKey(name: 'duration_min')  double durationMin, @JsonKey(name: 'duration_s')  double? durationS, @JsonKey(name: 'fare_estimate_dinars')  double? fareDinars,  List<Map<String, dynamic>> gaps, @JsonKey(name: 'geometry_complete')  bool geometryComplete,  List<PlanLeg> legs, @JsonKey(name: 'modes_used')  List<String> modesUsed,  bool estimated,  String? label)  $default,) {final _that = this;
switch (_that) {
case _PlanItinerary():
return $default(_that.id,_that.durationMin,_that.durationS,_that.fareDinars,_that.gaps,_that.geometryComplete,_that.legs,_that.modesUsed,_that.estimated,_that.label);case _:
  throw StateError('Unexpected subclass');

}
}
/// A variant of `when` that fallback to returning `null`
///
/// It is equivalent to doing:
/// ```dart
/// switch (sealedClass) {
///   case Subclass(:final field):
///     return ...;
///   case _:
///     return null;
/// }
/// ```

@optionalTypeArgs TResult? whenOrNull<TResult extends Object?>(TResult? Function( String id, @JsonKey(name: 'duration_min')  double durationMin, @JsonKey(name: 'duration_s')  double? durationS, @JsonKey(name: 'fare_estimate_dinars')  double? fareDinars,  List<Map<String, dynamic>> gaps, @JsonKey(name: 'geometry_complete')  bool geometryComplete,  List<PlanLeg> legs, @JsonKey(name: 'modes_used')  List<String> modesUsed,  bool estimated,  String? label)?  $default,) {final _that = this;
switch (_that) {
case _PlanItinerary() when $default != null:
return $default(_that.id,_that.durationMin,_that.durationS,_that.fareDinars,_that.gaps,_that.geometryComplete,_that.legs,_that.modesUsed,_that.estimated,_that.label);case _:
  return null;

}
}

}

/// @nodoc
@JsonSerializable()

class _PlanItinerary extends PlanItinerary {
  const _PlanItinerary({required this.id, @JsonKey(name: 'duration_min') required this.durationMin, @JsonKey(name: 'duration_s') this.durationS, @JsonKey(name: 'fare_estimate_dinars') this.fareDinars,  List<Map<String, dynamic>> gaps = const <Map<String, dynamic>>[], @JsonKey(name: 'geometry_complete') this.geometryComplete = false,  List<PlanLeg> legs = const <PlanLeg>[], @JsonKey(name: 'modes_used')  List<String> modesUsed = const <String>[], this.estimated = false, this.label}): _gaps = gaps,_legs = legs,_modesUsed = modesUsed,super._();
  factory _PlanItinerary.fromJson(Map<String, dynamic> json) => _$PlanItineraryFromJson(json);

@override final  String id;
@override@JsonKey(name: 'duration_min') final  double durationMin;
@override@JsonKey(name: 'duration_s') final  double? durationS;
@override@JsonKey(name: 'fare_estimate_dinars') final  double? fareDinars;
/// Per-leg geometry gaps (informational). The authoritative completeness
/// flag is [geometryComplete].
 final  List<Map<String, dynamic>> _gaps;
/// Per-leg geometry gaps (informational). The authoritative completeness
/// flag is [geometryComplete].
@override@JsonKey() List<Map<String, dynamic>> get gaps {
  if (_gaps is EqualUnmodifiableListView) return _gaps;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_gaps);
}

@override@JsonKey(name: 'geometry_complete') final  bool geometryComplete;
 final  List<PlanLeg> _legs;
@override@JsonKey() List<PlanLeg> get legs {
  if (_legs is EqualUnmodifiableListView) return _legs;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_legs);
}

 final  List<String> _modesUsed;
@override@JsonKey(name: 'modes_used') List<String> get modesUsed {
  if (_modesUsed is EqualUnmodifiableListView) return _modesUsed;
  // ignore: implicit_dynamic_type
  return EqualUnmodifiableListView(_modesUsed);
}

@override@JsonKey() final  bool estimated;
@override final  String? label;

/// Create a copy of PlanItinerary
/// with the given fields replaced by the non-null parameter values.
@override @JsonKey(includeFromJson: false, includeToJson: false)
@pragma('vm:prefer-inline')
_$PlanItineraryCopyWith<_PlanItinerary> get copyWith => __$PlanItineraryCopyWithImpl<_PlanItinerary>(this, _$identity);

@override
Map<String, dynamic> toJson() {
  return _$PlanItineraryToJson(this, );
}

@override
bool operator ==(Object other) {
    return identical(this, other) || (other.runtimeType == runtimeType&&other is _PlanItinerary&&(identical(other.id, id) || other.id == id)&&(identical(other.durationMin, durationMin) || other.durationMin == durationMin)&&(identical(other.durationS, durationS) || other.durationS == durationS)&&(identical(other.fareDinars, fareDinars) || other.fareDinars == fareDinars)&&const DeepCollectionEquality().equals(other.gaps, _gaps)&&(identical(other.geometryComplete, geometryComplete) || other.geometryComplete == geometryComplete)&&const DeepCollectionEquality().equals(other.legs, _legs)&&const DeepCollectionEquality().equals(other.modesUsed, _modesUsed)&&(identical(other.estimated, estimated) || other.estimated == estimated)&&(identical(other.label, label) || other.label == label));
}

@JsonKey(includeFromJson: false, includeToJson: false)
@override
int get hashCode {
    return Object.hash(runtimeType,id,durationMin,durationS,fareDinars,const DeepCollectionEquality().hash(_gaps),geometryComplete,const DeepCollectionEquality().hash(_legs),const DeepCollectionEquality().hash(_modesUsed),estimated,label);
}

@override
String toString() {
    return 'PlanItinerary(id: $id, durationMin: $durationMin, durationS: $durationS, fareDinars: $fareDinars, gaps: $gaps, geometryComplete: $geometryComplete, legs: $legs, modesUsed: $modesUsed, estimated: $estimated, label: $label)';
}


}

/// @nodoc
abstract mixin class _$PlanItineraryCopyWith<$Res> implements $PlanItineraryCopyWith<$Res> {
  factory _$PlanItineraryCopyWith(_PlanItinerary value, $Res Function(_PlanItinerary) _then) = __$PlanItineraryCopyWithImpl;
@override @useResult
$Res call({
 String id,@JsonKey(name: 'duration_min') double durationMin,@JsonKey(name: 'duration_s') double? durationS,@JsonKey(name: 'fare_estimate_dinars') double? fareDinars, List<Map<String, dynamic>> gaps,@JsonKey(name: 'geometry_complete') bool geometryComplete, List<PlanLeg> legs,@JsonKey(name: 'modes_used') List<String> modesUsed, bool estimated, String? label
});




}
/// @nodoc
class __$PlanItineraryCopyWithImpl<$Res>
    implements _$PlanItineraryCopyWith<$Res> {
  __$PlanItineraryCopyWithImpl(this._self, this._then);

  final _PlanItinerary _self;
  final $Res Function(_PlanItinerary) _then;

/// Create a copy of PlanItinerary
/// with the given fields replaced by the non-null parameter values.
@override @pragma('vm:prefer-inline') $Res call({Object? id = null,Object? durationMin = null,Object? durationS = freezed,Object? fareDinars = freezed,Object? gaps = null,Object? geometryComplete = null,Object? legs = null,Object? modesUsed = null,Object? estimated = null,Object? label = freezed,}) {
  return _then(_PlanItinerary(
id: null == id ? _self.id : id // ignore: cast_nullable_to_non_nullable
as String,durationMin: null == durationMin ? _self.durationMin : durationMin // ignore: cast_nullable_to_non_nullable
as double,durationS: freezed == durationS ? _self.durationS : durationS // ignore: cast_nullable_to_non_nullable
as double?,fareDinars: freezed == fareDinars ? _self.fareDinars : fareDinars // ignore: cast_nullable_to_non_nullable
as double?,gaps: null == gaps ? _self._gaps : gaps // ignore: cast_nullable_to_non_nullable
as List<Map<String, dynamic>>,geometryComplete: null == geometryComplete ? _self.geometryComplete : geometryComplete // ignore: cast_nullable_to_non_nullable
as bool,legs: null == legs ? _self._legs : legs // ignore: cast_nullable_to_non_nullable
as List<PlanLeg>,modesUsed: null == modesUsed ? _self._modesUsed : modesUsed // ignore: cast_nullable_to_non_nullable
as List<String>,estimated: null == estimated ? _self.estimated : estimated // ignore: cast_nullable_to_non_nullable
as bool,label: freezed == label ? _self.label : label // ignore: cast_nullable_to_non_nullable
as String?,
  ));
}


}

// dart format on

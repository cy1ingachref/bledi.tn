import 'package:freezed_annotation/freezed_annotation.dart';
import 'package:latlong2/latlong.dart';

part 'plan.freezed.dart';
part 'plan.g.dart';

/// Decodes a `{"lat": .., "lon": ..}` object (the `/route/plan` leg endpoint
/// shape) into a [LatLng]. Unlike the `/route/transit` steps, plan endpoints are
/// objects rather than `[lat, lon]` arrays, so a separate converter is required.
LatLng planLatLngFromJson(Map<String, dynamic> json) {
  final lat = (json['lat'] as num?)?.toDouble();
  final lon = (json['lon'] as num?)?.toDouble();
  if (lat == null || lon == null || lat.isNaN || lon.isNaN) {
    throw FormatException('Invalid plan lat/lon object: $json');
  }
  return LatLng(lat, lon);
}

/// Decodes a plan leg's `geometry` (`[[lat, lon], ...]`) into [LatLng]s.
///
/// Malformed entries are dropped rather than throwing, so one bad point cannot
/// discard an entire leg's geometry.
List<LatLng> planGeometryFromJson(List<dynamic>? json) {
  if (json == null) return const <LatLng>[];
  final out = <LatLng>[];
  for (final entry in json) {
    if (entry is List && entry.length >= 2) {
      final lat = (entry[0] as num?)?.toDouble();
      final lon = (entry[1] as num?)?.toDouble();
      if (lat != null && lon != null && !lat.isNaN && !lon.isNaN) {
        out.add(LatLng(lat, lon));
      }
    }
  }
  return out;
}

/// Converts a [LatLng] to the `{lat, lon}` object `/route/plan` emits, so
/// [PlanLeg.toJson] round-trips through the wire shape instead of a GeoJSON
/// default (`{coordinates: [lon, lat]}`), which the decoder would reject.
Map<String, double> planLatLngToJson(LatLng point) => {
  'lat': point.latitude,
  'lon': point.longitude,
};

/// Converts a leg's `[LatLng, ...]` geometry to the `[[lat, lon], ...]` array.
List<List<double>> planGeometryToJson(List<LatLng> points) => [
  for (final p in points) [p.latitude, p.longitude],
];

/// One leg of a `/route/plan` itinerary.
///
/// Mirrors a leg of `GET /api/v1/route/plan`. Unlike the retired
/// `/route/transit` steps, the leg carries its own `duration_min` and
/// `wait_min`, and geometry completeness is reported per itinerary (see
/// [PlanItinerary.geometryComplete]) rather than per leg.
@freezed
abstract class PlanLeg with _$PlanLeg {
  const PlanLeg._();

  const factory PlanLeg({
    /// `walk` | `ride` | `taxi` | `transfer`.
    required String type,

    /// `{"lat": .., "lon": ..}` — leg origin.
    @JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson)
    required LatLng from,

    /// `{"lat": .., "lon": ..}` — leg destination.
    @JsonKey(fromJson: planLatLngFromJson, toJson: planLatLngToJson)
    required LatLng to,

    /// Ordered `[lat, lon]` real geometry, when the backend has it. Empty means
    /// "no geometry" — the caller must NOT substitute a straight line across a
    /// gap; see [PlanItinerary.geometryComplete].
    @JsonKey(fromJson: planGeometryFromJson, toJson: planGeometryToJson)
    @Default(<LatLng>[])
    List<LatLng> geometry,

    @JsonKey(name: 'to_name') String? toName,
    @JsonKey(name: 'from_name') String? fromName,
    String? line,
    String? mode,

    /// Backend duration in **minutes** for this leg. Present on `/route/plan`;
    /// null only if the API omits it, in which case the UI must show unknown.
    @JsonKey(name: 'duration_min') double? durationMin,

    /// Backend first-booking wait in **minutes**, when the API provides one.
    @JsonKey(name: 'wait_min') double? waitMin,

    @JsonKey(name: 'distance_m') double? distanceMeters,
    String? label,

    @JsonKey(name: 'from_id') String? fromId,
    @JsonKey(name: 'to_id') String? toId,

    /// True when the backend flagged that geometry is missing for this leg.
    @JsonKey(name: 'needs_geometry') @Default(false) bool needsGeometry,
  }) = _PlanLeg;

  factory PlanLeg.fromJson(Map<String, dynamic> json) =>
      _$PlanLegFromJson(json);

  bool get isRide => type == 'ride';
  bool get isWalk => type == 'walk';
  bool get isTaxi => type == 'taxi';
  bool get isTransfer => type == 'transfer';

  /// True when this leg has real polyline geometry to draw.
  bool get hasGeometry => geometry.length >= 2;

  /// The single best label for the leg's destination.
  String get endLabel {
    if (toName != null && toName!.trim().isNotEmpty) return toName!.trim();
    if (label != null && label!.trim().isNotEmpty) return label!.trim();
    return '';
  }
}

/// A display-ready leg produced by [PlanItinerary.displaySteps]: either one raw
/// leg (walk/taxi/transfer) or a group of consecutive same-line, same-mode ride
/// legs that actually continue at the previous stop (the web's rule).
class PlanLegDisplay {
  const PlanLegDisplay._(this.leg, {this.stops = 1, this.waitMin});

  /// The representative (first) raw leg.
  final PlanLeg leg;

  /// Number of stops/hops the group covers (1 for a non-ride leg).
  final int stops;

  /// The first boarding wait of a grouped ride; null when unknown/absent.
  final double? waitMin;

  bool get isRide => leg.type == 'ride';
  bool get isWalk => leg.type == 'walk';
  bool get isTaxi => leg.type == 'taxi';
  bool get isTransfer => leg.type == 'transfer';

  String get type => leg.type;
  String get mode => leg.mode ?? 'bus';
  String? get line => leg.line;
  String? get fromName => leg.fromName;
  String? get toName => leg.toName;
  double? get durationMin => leg.durationMin;
  double? get distanceMeters => leg.distanceMeters;
  String? get label => leg.label;

  /// Target shown for a walk: the next ride's boarding stop, or the final
  /// destination when this is the last leg. Never the trip destination by
  /// default (that would be wrong for access walks).
  String? targetFor(List<PlanLegDisplay> all, int index) {
    if (isRide) return toName;
    final next = index + 1 < all.length ? all[index + 1] : null;
    if (next != null && next.isRide && (next.fromName?.isNotEmpty ?? false)) {
      return next.fromName;
    }
    // Last leg (or no following ride): the final destination.
    if (index == all.length - 1) return leg.toName ?? leg.endLabel;
    return null;
  }
}

/// The `/api/v1/route/plan` response: up to N itineraries, each with legs,
/// geometry completeness, gaps and per-leg waits/durations.
@freezed
abstract class PlanResponse with _$PlanResponse {
  const PlanResponse._();

  const factory PlanResponse({
    @Default(<PlanItinerary>[]) List<PlanItinerary> itineraries,
    @Default(<String>[]) List<String> availableModes,
    String? message,
    String? error,
  }) = _PlanResponse;

  factory PlanResponse.fromJson(Map<String, dynamic> json) =>
      _$PlanResponseFromJson(json);

  bool get hasError => error != null && error!.isNotEmpty;

  /// The options to show, fastest first, capped at three (the mobile shows at
  /// most three).
  List<PlanItinerary> get options => itineraries.take(3).toList();

  PlanItinerary? get primary => options.isEmpty ? null : options.first;
}

/// One itinerary option from `/route/plan`.
@freezed
abstract class PlanItinerary with _$PlanItinerary {
  const PlanItinerary._();

  const factory PlanItinerary({
    required String id,
    @JsonKey(name: 'duration_min') required double durationMin,
    @JsonKey(name: 'duration_s') double? durationS,
    @JsonKey(name: 'fare_estimate_dinars') double? fareDinars,

    /// Per-leg geometry gaps (informational). The authoritative completeness
    /// flag is [geometryComplete].
    @Default(<Map<String, dynamic>>[]) List<Map<String, dynamic>> gaps,

    @JsonKey(name: 'geometry_complete') @Default(false) bool geometryComplete,
    @Default(<PlanLeg>[]) List<PlanLeg> legs,
    @JsonKey(name: 'modes_used') @Default(<String>[]) List<String> modesUsed,
    @Default(false) bool estimated,
    String? label,
  }) = _PlanItinerary;

  factory PlanItinerary.fromJson(Map<String, dynamic> json) =>
      _$PlanItineraryFromJson(json);

  int get gapCount => gaps.length;

  /// True when every leg carries real geometry (or there is nothing to draw).
  bool get hasAnyGeometry => legs.any((l) => l.hasGeometry);

  /// The legs that carry real geometry (>= 2 points), in travel order.
  ///
  /// The map draws only these. A leg with no geometry is skipped entirely — it
  /// is never connected to its neighbours by a straight line, so a geometry gap
  /// renders as a visible break instead of a fabricated segment.
  List<PlanLeg> get drawableLegs =>
      legs.where((l) => l.geometry.length >= 2).toList();

  /// First boarding wait only: the first leg that reports one. Later legs' waits
  /// are not additional boarding waits. Hidden by the UI when null.
  double? get firstBoardingWaitMin {
    for (final leg in legs) {
      final w = leg.waitMin;
      if (w != null && w.isFinite) return w < 0 ? 0 : w;
    }
    return null;
  }

  /// The display steps for the panel. Consecutive ride legs that continue at the
  /// previous stop on the same line and mode are merged into one step (the web's
  /// rule), keeping the first wait and summing driving time; walks/taxes/
  /// transfers stay single and target the next boarding stop (or the final
  /// destination when they are the last step).
  List<PlanLegDisplay> get displaySteps {
    final out = <PlanLegDisplay>[];
    var i = 0;
    while (i < legs.length) {
      final leg = legs[i];
      if (!leg.isRide) {
        out.add(PlanLegDisplay._(leg));
        i++;
        continue;
      }
      final group = <PlanLeg>[leg];
      var j = i + 1;
      while (j < legs.length &&
          legs[j].isRide &&
          _continuesRide(group.last, legs[j], legs[j].line ?? '')) {
        group.add(legs[j]);
        j++;
      }
      // Keep the first wait (group.first), sum driving time for the rest, and
      // count the hops so a long ride reads as one step with a stop count.
      var duration = group.first.durationMin ?? 0;
      for (var k = 1; k < group.length; k++) {
        duration += _drivingMin(group[k]);
      }
      final representative = group.first.copyWith(
        to: group.last.to,
        toName: group.last.toName ?? group.first.toName,
        toId: group.last.toId ?? group.first.toId,
        durationMin: duration,
      );
      out.add(
        PlanLegDisplay._(
          representative,
          stops: group.length,
          waitMin: _firstWaitOf(group),
        ),
      );
      i = j;
    }
    return out;
  }

  /// Number of vehicle changes between ride groups (a rough but honest transfer
  /// count; `/route/plan` does not return a dedicated transfers field).
  int get transfers {
    var count = 0;
    String? lastMode;
    for (final step in displaySteps) {
      if (step.isRide) {
        final m = step.mode;
        if (lastMode != null && m != lastMode) count++;
        lastMode = m;
      }
    }
    return count;
  }

  /// Distinct line identifiers used, in first-appearance order.
  List<String> get lineLabels {
    final seen = <String>{};
    final out = <String>[];
    for (final step in displaySteps) {
      final line = step.line;
      if (step.isRide && line != null && line.isNotEmpty && seen.add(line)) {
        out.add(line);
      }
    }
    return out;
  }

  bool get hasFare => fareDinars != null && fareDinars! > 0;

  /// Every leg destination in travel order, for the map markers.
  List<PlanMilestone> get milestones {
    final out = <PlanMilestone>[];
    for (final leg in legs) {
      if (leg.from == leg.to) continue; // zero-length
      final name = leg.toName ?? leg.fromName ?? leg.endLabel;
      if (name.isEmpty) continue;
      out.add(
        PlanMilestone(
          point: leg.to,
          name: name,
          mode: leg.isRide ? (leg.mode ?? 'bus') : leg.type,
          line: leg.isRide ? leg.line : null,
          isDestination: leg == legs.last,
        ),
      );
    }
    return out;
  }

  /// Every point used to fit the camera: geometry where present, endpoints
  /// otherwise.
  List<LatLng> get allPoints {
    final out = <LatLng>[];
    for (final leg in legs) {
      if (leg.geometry.length >= 2) {
        out.addAll(leg.geometry);
      } else {
        out
          ..add(leg.from)
          ..add(leg.to);
      }
    }
    return out;
  }

  static bool _continuesRide(PlanLeg current, PlanLeg leg, String line) {
    if (line.isEmpty || line != (current.line ?? '')) return false;
    if (leg.mode != current.mode) return false;
    if (leg.fromId != null && current.toId != null) {
      return leg.fromId == current.toId;
    }
    if (leg.fromName != null && current.toName != null) {
      return leg.fromName == current.toName;
    }
    return false; // cannot prove contiguity: keep the legs separate
  }

  static double _drivingMin(PlanLeg leg) {
    final d = leg.durationMin ?? 0;
    final w = leg.waitMin ?? 0;
    return (d - w).isFinite ? (d - w).clamp(0.0, double.infinity) : d;
  }

  static double? _firstWaitOf(List<PlanLeg> group) {
    for (final leg in group) {
      final w = leg.waitMin;
      if (w != null && w.isFinite) return w < 0 ? 0 : w;
    }
    return null;
  }
}

/// One labelled point along a route, in travel order.
class PlanMilestone {
  const PlanMilestone({
    required this.point,
    required this.name,
    required this.mode,
    this.line,
    this.isDestination = false,
  });

  final LatLng point;
  final String name;
  final String mode;
  final String? line;
  final bool isDestination;
}

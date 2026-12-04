import 'dart:async';

import 'package:easy_localization/easy_localization.dart';
import 'package:flutter/material.dart';
import 'package:flutter_map/flutter_map.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:latlong2/latlong.dart';

import '../../../core/constants.dart';
import '../../../core/theme.dart';
import '../../../core/utils/state.dart';
import '../../../data/models/plan.dart';
import '../../../providers/providers.dart';
import '../../stations/station_map_layer.dart';
import '../../stations/station_map_model.dart';

/// Shared OSM tile layer configuration.
///
/// OSM's public tile server requires a valid identifying User-Agent/Referer
/// and fair use; see https://operations.osmfoundation.org/policies/tiles/
TileLayer buildOsmTileLayer() => TileLayer(
  urlTemplate: AppConstants.osmTileUrl,
  userAgentPackageName: 'tn.bledi.app',
  maxNativeZoom: 19,
);

/// Renders the selected route as per-leg polylines plus stop markers.
///
/// Only legs that carry real geometry are drawn. A leg without geometry is
/// skipped entirely -- it is never connected to its neighbours by a straight
/// line, so a geometry gap (`geometry_complete: false`) renders as a visible
/// break instead of a fabricated segment. The panel shows a notice explaining
/// the break.
class RouteOverlay extends ConsumerWidget {
  const RouteOverlay({super.key, required this.itinerary});

  final PlanItinerary itinerary;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final drawable = itinerary.drawableLegs;
    if (drawable.isEmpty) return const SizedBox.shrink();

    return PolylineLayer(
      polylines: [
        // A soft casing under each leg that has geometry. Drawing the casing per
        // leg (rather than one concatenated path) means a gap cannot be bridged:
        // a leg with no geometry simply has no casing or line.
        for (final leg in drawable)
          if (leg.geometry.length >= 2)
            Polyline(
              points: leg.geometry,
              strokeWidth: 11,
              color: Colors.white.withValues(alpha: 0.55),
              borderColor: Colors.white.withValues(alpha: 0.0),
              borderStrokeWidth: 0,
              strokeCap: StrokeCap.round,
              strokeJoin: StrokeJoin.round,
            ),
        for (final leg in drawable)
          if (leg.geometry.length >= 2)
            Polyline(
              points: leg.geometry,
              strokeWidth: leg.isWalk ? 4 : 7,
              color: planStepColor(leg)
                  .withValues(alpha: leg.isWalk ? 0.9 : 1.0),
              borderColor: Colors.white.withValues(alpha: 0.9),
              borderStrokeWidth: leg.isWalk ? 0.8 : 1.4,
              pattern: leg.isWalk
                  ? StrokePattern.dashed(segments: const [10, 8])
                  : const StrokePattern.solid(),
              strokeCap: StrokeCap.round,
              strokeJoin: StrokeJoin.round,
            ),
      ],
    );
  }

  /// Markers for the route: every station it passes, in travel order.
  ///
  /// Built from the legs themselves so every stop of a long ride gets a dot
  /// (the old rule only marked where consecutive steps failed to meet). Legs
  /// without a destination label or with zero length are skipped.
  static List<Marker> buildMarkers(PlanItinerary itinerary) {
    final markers = <Marker>[];
    var order = 0;
    for (final leg in itinerary.legs) {
      if (leg.from == leg.to) continue;
      final name =
          leg.toName ??
          (leg.label?.isNotEmpty == true ? leg.label : null) ??
          leg.fromName;
      if (name == null || name.trim().isEmpty) continue;
      order++;
      if (leg == itinerary.legs.last) {
        markers.add(routeEndpointMarker(leg.to, leg));
      } else {
        markers.add(
          routeMilestoneMarker(
            order,
            leg.to,
            name,
            leg.type,
            planStepColor(leg),
          ),
        );
      }
    }
    return markers;
  }
}

/// A numbered milestone dot for a station along the route.
///
/// The number is the stop's order along the journey. Size encodes importance:
/// transfers largest, plain intermediate stops smaller, walk/taxi touches the
/// smallest so they do not compete with the transit stops they sit between.
Marker routeMilestoneMarker(
  int order,
  LatLng point,
  String name,
  String type,
  Color color,
) {
  final diameter = switch (type) {
    'transfer' => 22.0,
    'walk' || 'taxi' => 13.0,
    _ => 17.0,
  };
  return Marker(
    point: point,
    width: diameter,
    height: diameter,
    alignment: Alignment.center,
    child: Container(
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.95),
        shape: BoxShape.circle,
        border: Border.all(color: Colors.white, width: 2.5),
        boxShadow: const [
          BoxShadow(
            color: Color(0x33000000),
            blurRadius: 4,
            offset: Offset(0, 1),
          ),
        ],
      ),
      alignment: Alignment.center,
      child: Text(
        '$order',
        style: TextStyle(
          color: Colors.white,
          fontSize: diameter <= 13 ? 8 : (diameter <= 17 ? 9.5 : 10.5),
          fontWeight: FontWeight.w700,
          height: 1,
        ),
      ),
    ),
  );
}

/// Larger mode-coloured pin for the final destination.
Marker routeEndpointMarker(LatLng point, PlanLeg leg) => Marker(
  point: point,
  width: 30,
  height: 30,
  child: DecoratedBox(
    decoration: BoxDecoration(
      color: planStepColor(leg),
      shape: BoxShape.circle,
      border: Border.all(color: Colors.white, width: 3),
      boxShadow: const [BoxShadow(color: Colors.black26, blurRadius: 6)],
    ),
    child: Icon(
      leg.isRide ? Icons.directions_bus : Icons.place,
      size: 14,
      color: Colors.white,
    ),
  ),
);

/// Mode colour for a plan leg. The `/route/plan` leg does not carry a line
/// colour, so the per-mode theme colour is used (distinct per transport).
Color planStepColor(PlanLeg leg) =>
    AppTheme.stepColor(leg.isRide ? (leg.mode ?? 'bus') : leg.type);

/// Localised label for a plan leg's mode or type.
String planStepLabel(BuildContext context, PlanLegDisplay step) {
  final key = step.isRide ? step.mode : step.type;
  return switch (key) {
    'walk' => 'walk'.tr(),
    'ride' => 'ride'.tr(),
    'transfer' => 'transfer'.tr(),
    'taxi' => 'taxi'.tr(),
    'bus' => 'bus'.tr(),
    'metro' => 'metro'.tr(),
    'tram' => 'tram'.tr(),
    'train' || 'rfr' => 'train'.tr(),
    _ => key,
  };
}

/// Icon for a plan leg's mode or type.
IconData planStepIcon(PlanLegDisplay step) {
  final key = step.isRide ? step.mode : step.type;
  return switch (key) {
    'walk' => Icons.directions_walk,
    'taxi' => Icons.local_taxi,
    'transfer' => Icons.swap_horiz,
    'metro' => Icons.subway,
    'tram' => Icons.tram,
    'train' || 'rfr' => Icons.train,
    'bus' => Icons.directions_bus,
    _ => Icons.directions_bus,
  };
}

/// The interactive map: OSM tiles, the route overlay, and the origin /
/// destination pins.
class BlediMap extends ConsumerStatefulWidget {
  const BlediMap({
    super.key,
    required this.controller,
    required this.onLongPress,
    this.onStationTap,
    this.onCityTap,
    this.children = const [],
  });

  final MapController controller;

  /// Fired when the user long-presses to drop a pin.
  final void Function(LatLng point) onLongPress;

  /// Fired when a station dot in the overlay is tapped.
  final void Function(MapStation station)? onStationTap;

  /// Fired when a city label is tapped.
  final void Function(CityGroup city)? onCityTap;

  /// Extra layers inserted below the route overlay.
  final List<Widget> children;

  @override
  ConsumerState<BlediMap> createState() => _BlediMapState();
}

class _BlediMapState extends ConsumerState<BlediMap> {
  bool _didAutoFitRoute = false;

  @override
  Widget build(BuildContext context) {
    final selection = ref.watch(routeSelectionProvider);
    final result = ref.watch(routingProvider);
    final itinerary = result.itinerary;
    final scheme = Theme.of(context).colorScheme;
    final showStations = ref.watch(stationOverlayProvider);

    // Fit the camera to the route once, when it first arrives.
    if (itinerary != null &&
        !_didAutoFitRoute &&
        itinerary.allPoints.length >= 2) {
      _didAutoFitRoute = true;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted) return;
        widget.controller.fitCamera(
          CameraFit.coordinates(
            coordinates: itinerary.allPoints,
            padding: const EdgeInsets.fromLTRB(56, 96, 56, 240),
            maxZoom: 16,
          ),
        );
      });
    }

    return FlutterMap(
      mapController: widget.controller,
      options: MapOptions(
        initialCenter: LatLng(AppConstants.tunisLat, AppConstants.tunisLon),
        initialZoom: AppConstants.tunisZoom,
        minZoom: 5,
        maxZoom: 18,
        backgroundColor: scheme.surfaceContainerHighest,
        cameraConstraint: CameraConstraint.contain(
          bounds: LatLngBounds(
            LatLng(AppConstants.tunisiaSouthLat, AppConstants.tunisiaWestLon),
            LatLng(AppConstants.tunisiaNorthLat, AppConstants.tunisiaEastLon),
          ),
        ),
        onLongPress: (tapPosition, point) => widget.onLongPress(point),
        // Feed the camera zoom to the provider so the station overlay can
        // switch between clustered and individual dots.
        onPositionChanged: (cameraPosition, hasGesture) {
          ref.read(mapZoomProvider.notifier).update(cameraPosition.zoom);
        },
        interactionOptions: const InteractionOptions(
          flags: InteractiveFlag.all & ~InteractiveFlag.rotate,
        ),
      ),
      children: [
        buildOsmTileLayer(),
        ...widget.children,
        // Station/stop overlay sits under the route so the itinerary always
        // reads on top of the network.
        if (showStations)
          StationMapLayer(
            onStationTap: widget.onStationTap,
            onCityTap: widget.onCityTap,
          ),
        if (itinerary != null && itinerary.legs.isNotEmpty) ...[
          RouteOverlay(itinerary: itinerary),
          MarkerLayer(markers: RouteOverlay.buildMarkers(itinerary)),
        ],
        _EndpointLayer(
          origin: selection.origin,
          destination: selection.destination,
        ),
        const _Attribution(),
      ],
    );
  }
}

/// Origin (green) and destination (red) pins.
class _EndpointLayer extends StatelessWidget {
  const _EndpointLayer({this.origin, this.destination});

  final MapPoint? origin;
  final MapPoint? destination;

  @override
  Widget build(BuildContext context) {
    return MarkerLayer(
      markers: [
        if (origin != null)
          Marker(
            point: LatLng(origin!.lat, origin!.lon),
            width: 32,
            height: 32,
            child: const _EndpointPin(
              color: Color(0xFF2F9E44),
              icon: Icons.trip_origin,
            ),
          ),
        if (destination != null)
          Marker(
            point: LatLng(destination!.lat, destination!.lon),
            width: 32,
            height: 32,
            child: const _EndpointPin(
              color: Color(0xFFE03131),
              icon: Icons.place,
            ),
          ),
      ],
    );
  }
}

class _EndpointPin extends StatelessWidget {
  const _EndpointPin({required this.color, required this.icon});

  final Color color;
  final IconData icon;

  @override
  Widget build(BuildContext context) {
    return Container(
      decoration: BoxDecoration(
        color: color,
        shape: BoxShape.circle,
        border: Border.all(color: Colors.white, width: 3),
        boxShadow: const [BoxShadow(color: Colors.black38, blurRadius: 8)],
      ),
      child: Icon(icon, color: Colors.white, size: 16),
    );
  }
}

/// OSM attribution — required by the tile usage policy.
class _Attribution extends StatelessWidget {
  const _Attribution();

  @override
  Widget build(BuildContext context) {
    return Align(
      alignment: Alignment.bottomRight,
      child: Padding(
        padding: const EdgeInsets.only(right: 6, bottom: 4),
        child: DecoratedBox(
          decoration: BoxDecoration(
            color: Colors.white.withValues(alpha: 0.75),
            borderRadius: BorderRadius.circular(4),
          ),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
            child: Text(
              AppConstants.osmAttribution,
              style: const TextStyle(fontSize: 9, color: Colors.black87),
            ),
          ),
        ),
      ),
    );
  }
}

/// Formats a duration in minutes as `1 h 05` / `45 min`.
String formatDuration(BuildContext context, double minutes) {
  final total = minutes.round();
  final h = total ~/ 60;
  final m = total % 60;
  if (h == 0) return '$m min';
  if (m == 0) return '$h h';
  return '$h h ${m.toString().padLeft(2, '0')}';
}

/// Formats a distance in metres as `450 m` / `3.2 km`.
String formatDistance(double meters) {
  if (meters < 1000) return '${meters.round()} m';
  return '${(meters / 1000).toStringAsFixed(1)} km';
}

/// Debounces text input — used by the station search field.
class Debouncer {
  Debouncer(this.duration);

  final Duration duration;
  Timer? _timer;

  void run(void Function() action) {
    _timer?.cancel();
    _timer = Timer(duration, action);
  }

  void dispose() => _timer?.cancel();
}

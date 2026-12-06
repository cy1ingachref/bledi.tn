import 'dart:math';

import 'package:dio/dio.dart';

import '../datasources/api_client.dart';
import '../models/health.dart';
import '../models/plan.dart';
import '../models/line.dart';

/// The great-circle distance in metres between two WGS84 points (haversine).
double routeDistanceMetres(
  double startLat,
  double startLon,
  double endLat,
  double endLon,
) {
  const double earthRadius = 6371000.0;
  double toRad(double d) => d * pi / 180.0;
  final dLat = toRad(endLat - startLat);
  final dLon = toRad(endLon - startLon);
  final a =
      sin(dLat / 2) * sin(dLat / 2) +
      cos(toRad(startLat)) * cos(toRad(endLat)) * sin(dLon / 2) * sin(dLon / 2);
  return 2 * earthRadius * asin(sqrt(a.clamp(0.0, 1.0)));
}

/// The largest origin/destination separation (in metres) still treated as a
/// single point: identical or within a few dozen metres is not a useful trip.
const double kTooCloseMetres = 30;

/// Thrown by [RoutingRepository.findPlanRoute] before the API is called when
/// the origin and destination are identical or within [kTooCloseMetres], so the
/// client can show a localized "too close" message instead of routing.
class RouteTooCloseException implements Exception {
  const RouteTooCloseException();

  @override
  String toString() => 'too_close';
}

/// Calls the local multi-modal transit router.
///
/// The routing algorithm itself lives in the backend
/// (`services/transit`); this app only requests and renders it.
class RoutingDataSource {
  RoutingDataSource(this._client);

  final ApiClient _client;

  /// `GET /api/v1/route/plan` -- multi-objective, mode-filtered routing.
  ///
  /// [include] / [exclude] are the user's transport selection, sent as
  /// `modes_include` / `modes_exclude`. The backend applies them INSIDE the
  /// search, so an excluded mode cannot appear in any leg (a client-side filter
  /// would only hide it while the router still priced it). Values are the
  /// backend wire names (`bus`, `metro`, `tram`, `train`, `louaj`) via
  /// [TransportMode.apiValue].
  ///
  /// Returns the typed [PlanResponse] -- itineraries, per-leg geometry/durations,
  /// `geometry_complete`/`gaps` and `estimated` -- or throws [ApiException] on an
  /// HTTP 400 (unknown mode name; the message lists the valid modes).
  Future<PlanResponse> fetchRoutePlan({
    required double startLat,
    required double startLon,
    required double endLat,
    required double endLon,
    List<String>? include,
    List<String>? exclude,
    String objective = 'fastest',
    int? maxTransfers,
    double? maxWalkM,
    int maxItineraries = 3,
    CancelToken? cancelToken,
  }) async {
    final query = <String, dynamic>{
      'start_lat': startLat,
      'start_lon': startLon,
      'end_lat': endLat,
      'end_lon': endLon,
      'objective': objective,
      'max_itineraries': maxItineraries,
      if (include case final List<String> v? when v.isNotEmpty)
        'modes_include': v.join(','),
      if (exclude case final List<String> v? when v.isNotEmpty)
        'modes_exclude': v.join(','),
      'max_transfers': ?maxTransfers,
      'max_walk_m': ?maxWalkM,
    };
    final data = await _client.getJson(
      '/api/v1/route/plan',
      query: query,
      cancelToken: cancelToken,
    );
    if (data is! Map<String, dynamic>) {
      throw const ApiException(
        'Unexpected route plan response shape',
        kind: ApiErrorKind.invalid,
      );
    }
    return PlanResponse.fromJson(data);
  }
}

/// Transit routing access for the UI layer.
class RoutingRepository {
  RoutingRepository(this._remote);

  final RoutingDataSource _remote;

  /// Requests the plan for the current selection.
  ///
  /// Returns the [PlanResponse] as-is (it may carry `error` or an empty
  /// itinerary list); the caller decides between a result, "no route" and a
  /// transport-level failure. Throws [ApiException] on a transport/HTTP error.
  Future<PlanResponse> findPlanRoute({
    required double startLat,
    required double startLon,
    required double endLat,
    required double endLon,
    List<String>? include,
    List<String>? exclude,
    String objective = 'fastest',
    int? maxTransfers,
    double? maxWalkM,
    int maxItineraries = 3,
    CancelToken? cancelToken,
  }) async {
    if (routeDistanceMetres(startLat, startLon, endLat, endLon) <=
        kTooCloseMetres) {
      throw const RouteTooCloseException();
    }
    return _remote.fetchRoutePlan(
      startLat: startLat,
      startLon: startLon,
      endLat: endLat,
      endLon: endLon,
      include: include,
      exclude: exclude,
      objective: objective,
      maxTransfers: maxTransfers,
      maxWalkM: maxWalkM,
      maxItineraries: maxItineraries,
      cancelToken: cancelToken,
    );
  }
}

/// Raw line/health calls.
class LinesDataSource {
  LinesDataSource(this._client);

  final ApiClient _client;

  Future<LinesResponse> fetchLines({
    int limit = 500,
    String? mode,
    String? operator,
  }) async {
    final data = await _client.getJson(
      '/api/v1/lines',
      query: {'limit': limit, 'mode': mode, 'operator': operator},
    );

    if (data is! Map<String, dynamic>) {
      throw const ApiException('Unexpected lines payload shape');
    }
    return LinesResponse.fromJson(data);
  }

  /// `GET /api/v1/health`.
  Future<Health> fetchHealth() async {
    final data = await _client.getJson('/api/v1/health');
    if (data is! Map<String, dynamic>) {
      throw const ApiException('Unexpected health payload shape');
    }
    return Health.fromJson(data);
  }
}

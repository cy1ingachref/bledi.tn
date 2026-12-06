import 'dart:async';

import 'package:dio/dio.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:geolocator/geolocator.dart';
import 'package:shared_preferences/shared_preferences.dart';

import '../core/constants.dart';
import '../core/utils/state.dart';
import '../data/datasources/api_client.dart';
import '../data/datasources/stations_data_source.dart';
import '../data/models/city.dart';
import '../data/models/health.dart';
import '../data/models/plan.dart';
import '../data/models/station.dart';
import '../data/repositories/routing_repository.dart';

/// Persisted backend base URL. Editable from Settings, so the app can be
/// pointed at a LAN host or staging deployment without a rebuild.
class BaseUrlNotifier extends Notifier<String> {
  static const _prefsKey = 'bledi.api_base_url';

  @override
  String build() {
    unawaited(_restore());
    return AppConstants.apiBaseUrl;
  }

  Future<void> _restore() async {
    try {
      final prefs = await SharedPreferences.getInstance();
      final stored = prefs.getString(_prefsKey);
      if (stored != null && stored.isNotEmpty && stored != state) {
        state = stored;
      }
    } catch (e) {
      debugPrint('Failed to restore base URL: $e');
    }
  }

  /// Updates and persists the URL. Rebuilds [apiClientProvider] automatically
  /// since it watches this provider.
  Future<void> setBaseUrl(String url) async {
    final cleaned = _normalize(url);
    if (cleaned.isEmpty || cleaned == state) return;
    state = cleaned;
    try {
      final prefs = await SharedPreferences.getInstance();
      await prefs.setString(_prefsKey, cleaned);
    } catch (e) {
      debugPrint('Failed to persist base URL: $e');
    }
  }

  static String _normalize(String url) {
    var cleaned = url.trim();
    if (cleaned.isEmpty) return '';
    if (!cleaned.startsWith('http://') && !cleaned.startsWith('https://')) {
      cleaned = 'http://$cleaned';
    }
    while (cleaned.endsWith('/')) {
      cleaned = cleaned.substring(0, cleaned.length - 1);
    }
    return cleaned;
  }
}

final baseUrlProvider = NotifierProvider<BaseUrlNotifier, String>(
  BaseUrlNotifier.new,
);

/// The single [ApiClient]; rebuilt whenever the base URL changes.
final apiClientProvider = Provider<ApiClient>((ref) {
  final baseUrl = ref.watch(baseUrlProvider);
  final client = ApiClient(baseUrl: baseUrl);
  ref.onDispose(client.close);
  return client;
});

final stationsDataSourceProvider = Provider<StationsDataSource>((ref) {
  return StationsDataSource(ref.watch(apiClientProvider));
});

final routingDataSourceProvider = Provider<RoutingDataSource>((ref) {
  return RoutingDataSource(ref.watch(apiClientProvider));
});

final linesDataSourceProvider = Provider<LinesDataSource>((ref) {
  return LinesDataSource(ref.watch(apiClientProvider));
});

final stationsRepositoryProvider = Provider<StationsRepository>((ref) {
  return StationsRepository(ref.watch(stationsDataSourceProvider));
});

final routingRepositoryProvider = Provider<RoutingRepository>((ref) {
  return RoutingRepository(ref.watch(routingDataSourceProvider));
});

/// All stations, loaded once and cached by [StationsRepository].
///
/// Deliberately NOT autoDispose: the station list is the app's base dataset and
/// re-fetching 1 711 records every time Home rebuilds would be wasteful.
final stationsProvider = FutureProvider<StationsPayload>((ref) async {
  return ref.watch(stationsRepositoryProvider).getAll();
});

/// Backend health, checked on demand from Settings / Home.
final healthProvider = FutureProvider.autoDispose<Health>((ref) async {
  return ref.watch(linesDataSourceProvider).fetchHealth();
});

/// Client-side station search query.
///
/// Riverpod 3 removed `StateProvider`, so this is a plain `Notifier`.
class StationSearchQueryNotifier extends Notifier<String> {
  @override
  String build() => '';

  void setQuery(String value) => state = value;

  void clear() => state = '';
}

final stationSearchQueryProvider =
    NotifierProvider<StationSearchQueryNotifier, String>(
      StationSearchQueryNotifier.new,
    );

/// Search results derived from the cached station list.
final stationSearchResultsProvider = Provider<List<Station>>((ref) {
  final query = ref.watch(stationSearchQueryProvider);
  if (query.trim().isEmpty) return const <Station>[];
  final repository = ref.watch(stationsRepositoryProvider);
  return repository.search(query);
});

// ── Routing state ──────────────────────────────────────────────────────────

/// Which endpoint the user is currently editing on the map.
enum SelectionTarget { origin, destination }

/// Current origin / destination selection and the active picker target.
class RouteSelection {
  const RouteSelection({
    this.origin,
    this.destination,
    this.target = SelectionTarget.origin,
  });

  final MapPoint? origin;
  final MapPoint? destination;
  final SelectionTarget target;

  bool get hasBoth => origin != null && destination != null;

  RouteSelection copyWith({
    MapPoint? origin,
    MapPoint? destination,
    SelectionTarget? target,
    bool clearOrigin = false,
    bool clearDestination = false,
  }) {
    return RouteSelection(
      origin: clearOrigin ? null : (origin ?? this.origin),
      destination: clearDestination ? null : (destination ?? this.destination),
      target: target ?? this.target,
    );
  }

  /// Swaps origin and destination.
  RouteSelection swapped() => RouteSelection(
    origin: destination,
    destination: origin,
    target: target == SelectionTarget.origin
        ? SelectionTarget.destination
        : SelectionTarget.origin,
  );

  @override
  bool operator ==(Object other) =>
      identical(this, other) ||
      other is RouteSelection &&
          other.origin == origin &&
          other.destination == destination &&
          other.target == target;

  @override
  int get hashCode => Object.hash(origin, destination, target);
}

class RouteSelectionNotifier extends Notifier<RouteSelection> {
  @override
  RouteSelection build() => const RouteSelection();

  void setOrigin(MapPoint point) => state = state.copyWith(
    origin: point,
    target: SelectionTarget.destination,
  );

  void setDestination(MapPoint point) => state = state.copyWith(
    destination: point,
    target: SelectionTarget.origin,
  );

  void swap() => state = state.swapped();

  void clear() => state = const RouteSelection();

  void setTarget(SelectionTarget target) => state = RouteSelection(
    origin: state.origin,
    destination: state.destination,
    target: target,
  );
}

final routeSelectionProvider =
    NotifierProvider<RouteSelectionNotifier, RouteSelection>(
      RouteSelectionNotifier.new,
    );

/// Distinct UI states; `errorMessage` always holds an l10n key, never raw
/// exception text.
enum RoutingStatus {
  idle,
  loading,
  ready,
  empty,
  error,
  invalid,
  offline,
  timeout,
  rateLimited,
  tooClose,
}

/// Result of the last routing request.
class RoutingResult {
  const RoutingResult({
    this.itinerary,
    this.errorMessage,
    this.isLoading = false,
    this.status = RoutingStatus.idle,
    this.showProgress = false,
    this.retryAfterSeconds = 0,
  });

  final PlanItinerary? itinerary;

  /// Localization key (e.g. `route_error_timeout`), not display text.
  final String? errorMessage;
  final bool isLoading;
  final RoutingStatus status;

  /// True once a request has been running for 3 s without completing.
  final bool showProgress;

  /// Seconds the retry button must stay disabled after HTTP 429 (capped at 60).
  final int retryAfterSeconds;

  bool get hasItinerary => itinerary != null && itinerary!.legs.isNotEmpty;
  bool get hasError => errorMessage != null && status != RoutingStatus.ready;
  bool get canRetry =>
      status == RoutingStatus.error ||
      status == RoutingStatus.invalid ||
      status == RoutingStatus.offline ||
      status == RoutingStatus.timeout ||
      status == RoutingStatus.rateLimited;

  RoutingResult copyWith({
    PlanItinerary? itinerary,
    String? errorMessage,
    bool? isLoading,
    bool clearError = false,
    RoutingStatus? status,
    bool? showProgress,
    int? retryAfterSeconds,
  }) {
    return RoutingResult(
      itinerary: itinerary ?? this.itinerary,
      errorMessage: clearError ? null : (errorMessage ?? this.errorMessage),
      isLoading: isLoading ?? this.isLoading,
      status: status ?? this.status,
      showProgress: showProgress ?? this.showProgress,
      retryAfterSeconds: retryAfterSeconds ?? this.retryAfterSeconds,
    );
  }
}

/// Which transports the user allows.
///
/// The set is a whitelist of the [TransportMode.selectable] modes. Empty is not
/// a valid state -- "no transport at all" is not a trip -- so
/// [TransportSelectionNotifier.toggle] refuses to remove the last one.
///
/// This is sent to the backend as `modes_include`, which is applied inside the
/// Dijkstra edge expansion, so a deselected transport cannot reappear in a leg.
/// A client-side filter would only hide it while the router still priced it.
class TransportSelectionNotifier extends Notifier<Set<TransportMode>> {
  @override
  Set<TransportMode> build() => TransportMode.selectable.toSet();

  /// Add or remove one mode. Refuses to empty the selection.
  bool toggle(TransportMode mode) {
    if (!TransportMode.selectable.contains(mode)) return false;
    final next = Set<TransportMode>.from(state);
    if (next.contains(mode)) {
      if (next.length <= 1) return false; // never leave the user with no modes
      next.remove(mode);
    } else {
      next.add(mode);
    }
    state = next;
    return true;
  }

  void selectOnly(TransportMode mode) {
    state = {mode};
  }

  void selectAll() => state = TransportMode.selectable.toSet();
}

final transportSelectionProvider =
    NotifierProvider<TransportSelectionNotifier, Set<TransportMode>>(
      TransportSelectionNotifier.new,
    );

/// Drives `/api/v1/route/plan` for the selected origin/destination.
///
/// A new search cancels the previous request and invalidates its generation so
/// a slow earlier response can never overwrite a newer result.
class RoutingNotifier extends Notifier<RoutingResult> {
  int _generation = 0;
  CancelToken? _cancelToken;
  Timer? _progressTimer;

  @override
  RoutingResult build() {
    ref.onDispose(() {
      _progressTimer?.cancel();
      _cancelToken?.cancel('disposed');
    });
    return const RoutingResult();
  }

  /// Requests a route for the current selection.
  ///
  /// Returns false when the selection is incomplete, the request failed, or a
  /// newer request superseded this one.
  Future<bool> routeCurrentSelection() async {
    final selection = ref.read(routeSelectionProvider);
    final origin = selection.origin;
    final destination = selection.destination;
    if (origin == null || destination == null) return false;

    final include = ref
        .read(transportSelectionProvider)
        .map((mode) => mode.apiValue)
        .where((value) => value.isNotEmpty)
        .toList(growable: false);

    final generation = ++_generation;
    _cancelToken?.cancel('superseded by a new search');
    _progressTimer?.cancel();
    final token = CancelToken();
    _cancelToken = token;
    state = const RoutingResult(status: RoutingStatus.loading, isLoading: true);
    _progressTimer = Timer(const Duration(seconds: 3), () {
      if (generation == _generation) {
        state = state.copyWith(showProgress: true);
      }
    });

    try {
      final response = await ref
          .read(routingRepositoryProvider)
          .findPlanRoute(
            startLat: origin.lat,
            startLon: origin.lon,
            endLat: destination.lat,
            endLon: destination.lon,
            include: include,
            cancelToken: token,
          );
      if (generation != _generation || token.isCancelled) return false;

      if (response.hasError) {
        state = const RoutingResult(
          status: RoutingStatus.invalid,
          errorMessage: 'route_error_invalid',
        );
        return false;
      }

      final itinerary = response.primary;
      if (itinerary == null || itinerary.legs.isEmpty) {
        state = const RoutingResult(
          status: RoutingStatus.empty,
          errorMessage: 'no_route',
        );
        return false;
      }

      // An identical endpoint pair, a zero duration or a route with no spread
      // is not a usable itinerary: report "no route" instead of drawing an
      // invisible polyline and a misleading "0 min" summary.
      final points = itinerary.allPoints;
      // Missing geometry is not degenerate: a geometry gap is a legitimate
      // degraded result and must reach "ready" so the panel can show its notice.
      final isDegenerate =
          itinerary.durationMin <= 0 ||
          (points.length > 1 && points.every((p) => p == points.first));
      if (isDegenerate) {
        state = const RoutingResult(
          status: RoutingStatus.empty,
          errorMessage: 'no_route',
        );
        return false;
      }

      state = RoutingResult(status: RoutingStatus.ready, itinerary: itinerary);
      return true;
    } on Object catch (e) {
      if (generation != _generation || token.isCancelled) return false;
      state = RoutingResult(
        status: _statusFor(e),
        errorMessage: _keyFor(e),
        retryAfterSeconds: e is ApiException ? e.retryAfterSeconds : 0,
      );
      return false;
    } finally {
      // A superseded request must not cancel the newer request's timer.
      if (generation == _generation) {
        _progressTimer?.cancel();
        _progressTimer = null;
      }
      if (identical(_cancelToken, token)) _cancelToken = null;
    }
  }

  void clear() {
    _generation++;
    _progressTimer?.cancel();
    _progressTimer = null;
    _cancelToken?.cancel('cleared');
    _cancelToken = null;
    state = const RoutingResult();
  }

  static RoutingStatus _statusFor(Object error) {
    if (error is RouteTooCloseException) return RoutingStatus.tooClose;
    if (error is ApiException) {
      return switch (error.kind) {
        ApiErrorKind.timeout => RoutingStatus.timeout,
        ApiErrorKind.offline => RoutingStatus.offline,
        ApiErrorKind.invalid => RoutingStatus.invalid,
        ApiErrorKind.rateLimited => RoutingStatus.rateLimited,
        ApiErrorKind.server || ApiErrorKind.unknown => RoutingStatus.error,
      };
    }
    return RoutingStatus.error;
  }

  /// Only localization keys are stored in state; raw error text is never shown.
  static String _keyFor(Object error) {
    if (error is RouteTooCloseException) return 'too_close';
    if (error is ApiException) {
      return switch (error.kind) {
        ApiErrorKind.timeout => 'route_error_timeout',
        ApiErrorKind.offline => 'route_error_offline',
        ApiErrorKind.invalid => 'route_error_invalid',
        ApiErrorKind.server => 'route_error_server',
        ApiErrorKind.rateLimited => 'route_error_rate_limited',
        ApiErrorKind.unknown => 'route_error_generic',
      };
    }
    return 'route_error_generic';
  }
}

final routingProvider = NotifierProvider<RoutingNotifier, RoutingResult>(
  RoutingNotifier.new,
);

/// Current map zoom level.
///
/// The station overlay needs this to decide between clustered and individual
/// dots. It is fed from the map's position callback rather than read back from
/// a controller, so it stays in sync during animated camera moves.
class MapZoomNotifier extends Notifier<double> {
  @override
  double build() => AppConstants.tunisZoom;

  void update(double zoom) {
    if ((zoom - state).abs() < 0.01) return;
    state = zoom;
  }
}

final mapZoomProvider = NotifierProvider<MapZoomNotifier, double>(
  MapZoomNotifier.new,
);

/// Whether the station/stop overlay is visible.
class StationOverlayNotifier extends Notifier<bool> {
  @override
  bool build() => true;

  void toggle() => state = !state;
  void set(bool value) => state = value;
}

final stationOverlayProvider = NotifierProvider<StationOverlayNotifier, bool>(
  StationOverlayNotifier.new,
);

/// Which transport categories the map shows.
class ModeFilterNotifier extends Notifier<Set<TransportMode>> {
  @override
  Set<TransportMode> build() => {
    TransportMode.rail,
    TransportMode.bus,
    TransportMode.louage,
  };

  void toggle(TransportMode mode) {
    final next = Set<TransportMode>.from(state);
    if (!next.remove(mode)) next.add(mode);
    // Never allow an empty selection: the map would show nothing at all.
    state = next.isEmpty ? {mode} : next;
  }

  void showAll() =>
      state = {TransportMode.rail, TransportMode.bus, TransportMode.louage};
}

final modeFilterProvider =
    NotifierProvider<ModeFilterNotifier, Set<TransportMode>>(
      ModeFilterNotifier.new,
    );

/// The city whose stations are currently shown, or null for the whole country.
class SelectedCityNotifier extends Notifier<String?> {
  @override
  String? build() => null;

  void select(String? city) => state = city;
}

final selectedCityProvider = NotifierProvider<SelectedCityNotifier, String?>(
  SelectedCityNotifier.new,
);

/// Cities derived from the loaded stations, largest first.
///
/// Computed from data already in memory, so it is available the moment the
/// station payload resolves and never needs its own request.
final citiesProvider = Provider<List<City>>((ref) {
  final payload = ref.watch(stationsProvider).asData?.value;
  if (payload == null) return const <City>[];
  return payload.citySummaries();
});

/// The user's GPS position, requested lazily.
class UserLocation {
  const UserLocation({this.lat, this.lon, this.isLoading = false, this.error});

  final double? lat;
  final double? lon;
  final bool isLoading;
  final String? error;

  bool get hasFix => lat != null && lon != null;
}

/// Requests the device GPS fix via geolocator.
///
/// Permission and platform failures are surfaced as [UserLocation.error]
/// rather than thrown, because every caller is UI code.
class UserLocationNotifier extends Notifier<UserLocation> {
  @override
  UserLocation build() => const UserLocation();

  Future<void> refresh() async {
    state = const UserLocation(isLoading: true);
    try {
      if (!await Geolocator.isLocationServiceEnabled()) {
        state = const UserLocation(error: 'location_disabled');
        return;
      }

      var permission = await Geolocator.checkPermission();
      if (permission == LocationPermission.denied) {
        permission = await Geolocator.requestPermission();
      }
      if (permission == LocationPermission.denied ||
          permission == LocationPermission.deniedForever) {
        state = const UserLocation(error: 'permission_denied');
        return;
      }

      final position = await Geolocator.getCurrentPosition(
        locationSettings: const LocationSettings(
          accuracy: LocationAccuracy.high,
          timeLimit: Duration(seconds: 15),
        ),
      );
      state = UserLocation(lat: position.latitude, lon: position.longitude);
    } on Object catch (e) {
      debugPrint('Location request failed: $e');
      state = UserLocation(error: 'unavailable');
    }
  }
}

final userLocationProvider =
    NotifierProvider<UserLocationNotifier, UserLocation>(
      UserLocationNotifier.new,
    );

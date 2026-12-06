import 'package:dio/dio.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:bledi_app/data/datasources/api_client.dart';
import 'package:bledi_app/data/repositories/routing_repository.dart';

/// Stands in for the real [ApiClient]: records the request and returns a
/// canned payload, so the query construction and parsing can be asserted
/// without a backend.
class _FakeApiClient extends ApiClient {
  _FakeApiClient() : super(baseUrl: 'http://test.invalid');

  dynamic payload = const <String, dynamic>{};
  Map<String, dynamic>? capturedQuery;
  String? capturedPath;

  @override
  Future<dynamic> getJson(
    String path, {
    Map<String, dynamic>? query,
    CancelToken? cancelToken,
  }) {
    capturedPath = path;
    capturedQuery = query;
    return Future.value(payload);
  }
}

void main() {
  late _FakeApiClient client;
  late RoutingRepository repo;

  setUp(() {
    client = _FakeApiClient();
    repo = RoutingRepository(RoutingDataSource(client));
  });

  test('sends the mode selection as modes_include / modes_exclude', () async {
    client.payload = const {
      'itineraries': <dynamic>[],
      'available_modes': <String>[],
    };

    await repo.findPlanRoute(
      startLat: 36.8,
      startLon: 10.1,
      endLat: 36.9,
      endLon: 10.2,
      include: const ['bus', 'metro'],
      exclude: const ['tram'],
    );

    expect(client.capturedPath, '/api/v1/route/plan');
    expect(client.capturedQuery?['modes_include'], 'bus,metro');
    expect(client.capturedQuery?['modes_exclude'], 'tram');
  });

  test('omits the mode filters when no selection is given', () async {
    client.payload = const {'itineraries': <dynamic>[]};

    await repo.findPlanRoute(startLat: 1, startLon: 2, endLat: 3, endLon: 4);

    expect(client.capturedQuery?.containsKey('modes_include'), isFalse);
    expect(client.capturedQuery?.containsKey('modes_exclude'), isFalse);
  });

  test(
    'parses a plan response into typed itineraries and drawable legs',
    () async {
      client.payload = {
        'itineraries': [
          {
            'id': 'x',
            'duration_min': 12.5,
            'geometry_complete': true,
            'modes_used': ['bus'],
            'legs': [
              {
                'type': 'walk',
                'from': {'lat': 36.8, 'lon': 10.1},
                'to': {'lat': 36.81, 'lon': 10.11},
                'duration_min': 2.0,
              },
              {
                'type': 'ride',
                'from': {'lat': 36.81, 'lon': 10.11},
                'to': {'lat': 36.9, 'lon': 10.2},
                'mode': 'bus',
                'line': 'bus_1',
                'duration_min': 10.0,
                'wait_min': 3.0,
                'geometry': [
                  [36.81, 10.11],
                  [36.9, 10.2],
                ],
              },
            ],
          },
        ],
      };

      final response = await repo.findPlanRoute(
        startLat: 1,
        startLon: 2,
        endLat: 3,
        endLon: 4,
      );

      expect(response.hasError, isFalse);
      expect(response.primary, isNotNull);
      expect(response.primary!.legs, hasLength(2));
      expect(response.primary!.durationMin, 12.5);
      // Only the ride carries geometry, so only it is drawable -- the walk is
      // skipped rather than drawn as a straight line.
      expect(response.primary!.drawableLegs, hasLength(1));
      expect(response.primary!.drawableLegs.single.mode, 'bus');
    },
  );

  test('throws ApiException on a non-map payload', () async {
    client.payload = [1, 2, 3];
    expect(
      () => repo.findPlanRoute(startLat: 1, startLon: 2, endLat: 3, endLon: 4),
      throwsA(isA<ApiException>()),
    );
  });

  test('rejects identical origin/destination before the API', () async {
    client.payload = const {'itineraries': <dynamic>[]};
    await expectLater(
      repo.findPlanRoute(
        startLat: 36.8065,
        startLon: 10.1815,
        endLat: 36.8065,
        endLon: 10.1815,
      ),
      throwsA(isA<RouteTooCloseException>()),
    );
    expect(client.capturedPath, isNull); // guard short-circuited: no request
  });

  test('rejects a near-identical ~20 m pair before the API', () async {
    client.payload = const {'itineraries': <dynamic>[]};
    await expectLater(
      repo.findPlanRoute(
        startLat: 36.8065,
        startLon: 10.1815,
        endLat: 36.8065,
        endLon: 10.1815 + 0.00022, // ~20 m at this latitude
      ),
      throwsA(isA<RouteTooCloseException>()),
    );
    expect(client.capturedPath, isNull);
  });

  test('still routes a normal (far) pair', () async {
    client.payload = const {'itineraries': <dynamic>[]};
    await repo.findPlanRoute(
      startLat: 36.8065,
      startLon: 10.1815,
      endLat: 36.8190,
      endLon: 10.1650, // ~1.7 km
    );
    expect(client.capturedPath, '/api/v1/route/plan');
  });

  test(
    'routeDistanceMetres is 0 for identical points and grows with distance',
    () {
      expect(routeDistanceMetres(36.8, 10.1, 36.8, 10.1), 0.0);
      expect(routeDistanceMetres(36.8, 10.1, 36.9, 10.1), greaterThan(10000));
    },
  );
}

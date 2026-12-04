import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';

import 'package:bledi_app/core/theme.dart';
import 'package:bledi_app/data/models/health.dart';
import 'package:bledi_app/data/models/line.dart';
import 'package:bledi_app/data/models/station.dart';

/// Verifies the models parse the exact payloads the backend emits.
///
/// Every fixture below is copied from a live `curl` against
/// the transit service @ 1711 stations / 232 lines, so a backend contract
/// drift fails these tests instead of silently mis-placing the map.
///
/// The `/route/plan` (live routing) contract is covered by
/// `test/plan_model_test.dart` (parsing, grouping, geometry gaps) and, against
/// a running backend, `test/integration/live_backend_test.dart`. The retired
/// `/route/transit` envelope and its per-step estimation lived in
/// `itinerary.dart`, which the `/route/plan` migration replaced.
void main() {
  group('Station', () {
    test('parses a GeoJSON feature the way the datasource does', () {
      // Captured from: GET /api/v1/stations (first feature).
      const feature = '''
      {
        "type": "Feature",
        "geometry": {"type": "Point", "coordinates": [10.6415928, 35.823063]},
        "properties": {
          "id": "sousse_bab_jdid",
          "name": "Sousse Bab Jdid",
          "lines": [
            {"route_short_name": null, "route_color": "829EC0",
             "direction": "Sousse Bab Jdid"},
            {"route_short_name": "", "route_color": "407E15",
             "direction": "Mahdia"}
          ]
        }
      }
      ''';
      final json = jsonDecodeCompat(feature);
      final coords = json['geometry']['coordinates'] as List;

      // GeoJSON order is [lon, lat] — the opposite of transit steps.
      final station = Station(
        id: json['properties']['id'] as String,
        name: json['properties']['name'] as String,
        lat: (coords[1] as num).toDouble(),
        lon: (coords[0] as num).toDouble(),
      );

      expect(station.name, 'Sousse Bab Jdid');
      expect(station.lat, closeTo(35.823063, 1e-9));
      expect(station.lon, closeTo(10.6415928, 1e-9));
    });

    test('treats an empty short name as absent', () {
      const line = StationLineRef(routeShortName: '', direction: 'Mahdia');
      expect(line.shortName, isNull);
      expect(line.label, 'Mahdia');
    });
  });

  group('Line', () {
    test('parses the lines envelope', () {
      // Captured from: GET /api/v1/lines?limit=1
      const json = '''
      {
        "lines": [
          {"id": "train_1_sncft", "number": "SNCFT", "short_name": null,
           "long_name": null, "mode": "train", "color": null,
           "route_id": "1", "stops_count": 29}
        ],
        "count": 232
      }
      ''';
      final response = LinesResponse.fromJson(jsonDecodeCompat(json));
      final line = response.lines.single;

      expect(response.count, 232);
      expect(line.id, 'train_1_sncft');
      expect(line.mode, 'train');
      expect(line.stopsCount, 29);
      // Falls back through shortName/longName/number to "SNCFT".
      expect(line.displayName, 'SNCFT');
    });

    test('normalises seed colours that omit the leading hash', () {
      expect(const Line(id: 'x', color: '829EC0').hexColor, '#829EC0');
      expect(const Line(id: 'x', color: '#829ec0').hexColor, '#829ec0');
      // Malformed values are rejected rather than crashing the map paint.
      expect(const Line(id: 'x', color: 'not-a-colour').hexColor, isNull);
      expect(const Line(id: 'x').hexColor, isNull);
    });
  });

  group('Health', () {
    test('parses /api/v1/health', () {
      // Captured live: {"status":"ok","version":"0.2.0",...}
      const json =
          '{"status":"ok","version":"0.2.0","service":"bledi.tn",'
          '"seed_file":"seed_all_tunisia_routes.tagged.json",'
          '"stations_count":1711,"lines_count":232}';
      final health = Health.fromJson(jsonDecodeCompat(json));

      expect(health.isHealthy, isTrue);
      expect(health.stationsCount, 1711);
      expect(health.linesCount, 232);
      expect(health.version, '0.2.0');
    });
  });

  group('TransportMode classification', () {
    test('maps backend mode names to categories', () {
      expect(TransportMode.fromName('bus'), TransportMode.bus);
      expect(TransportMode.fromName('train'), TransportMode.rail);
      // metro and tram are distinct from rail: collapsing them is what
      // stopped a user asking for 'no metro, trains are fine'.
      expect(TransportMode.fromName('metro'), TransportMode.metro);
      expect(TransportMode.fromName('tram'), TransportMode.tram);
      expect(TransportMode.fromName('rail'), TransportMode.rail);
      expect(TransportMode.fromName('taxi'), TransportMode.louage);
      expect(TransportMode.fromName('louage'), TransportMode.louage);
      expect(TransportMode.fromName('louage_red'), TransportMode.louage);
      // The wire value round-trips through modes_include / modes_exclude.
      expect(TransportMode.louage.apiValue, 'louaj');
      expect(TransportMode.rail.apiValue, 'train');
      expect(TransportMode.tram.apiValue, 'tram');
    });

    test('infers mode from seed line ids when mode is absent', () {
      // A stale backend sends only {id, name, lines}; the line names encode
      // the mode: bus_705_12, train_1_sncft, metro_56_tgm, rail_19_a.
      final bus = Station.fromJson({
        'id': 'x',
        'name': 'X',
        'lat': 36.8,
        'lon': 10.18,
        'lines': [
          {'route_short_name': null, 'direction': 'bus_705_12'},
        ],
      });
      expect(bus.transportMode, TransportMode.bus);
      expect(bus.hasDeclaredMode, isFalse);

      final metro = Station.fromJson({
        'id': 'y',
        'name': 'Y',
        'lat': 36.8,
        'lon': 10.18,
        'lines': [
          {'route_short_name': 'metro_56_tgm', 'direction': 'TGM'},
        ],
      });
      expect(metro.transportMode, TransportMode.metro);
    });

    test('prefers the declared mode over the line-id fallback', () {
      final station = Station.fromJson({
        'id': 'z',
        'name': 'Z',
        'lat': 36.8,
        'lon': 10.18,
        'mode': 'metro',
        'lines': [
          {'route_short_name': 'bus_705_12', 'direction': 'bus'},
        ],
      });
      expect(station.transportMode, TransportMode.metro);
      expect(station.hasDeclaredMode, isTrue);
    });

    test('unrecognised and empty modes degrade to unknown, never throw', () {
      expect(TransportMode.fromName(null), TransportMode.unknown);
      expect(TransportMode.fromName(''), TransportMode.unknown);
      expect(TransportMode.fromName('teletransport'), TransportMode.unknown);
      expect(TransportMode.all, hasLength(4));
    });

    test('a station with nothing usable resolves to unknown', () {
      final station = Station.fromJson({
        'id': 'q',
        'name': 'Q',
        'lat': 36.8,
        'lon': 10.18,
      });
      expect(station.transportMode, TransportMode.unknown);
    });
  });

  group('AppTheme', () {
    test('maps backend mode names to stable colours', () {
      expect(AppTheme.stepColor('metro'), AppTheme.metroColor);
      expect(AppTheme.stepColor('bus'), AppTheme.busColor);
      expect(AppTheme.stepColor('train'), AppTheme.trainColor);
      // Unknown modes must not throw.
      expect(AppTheme.stepColor('teletransport'), AppTheme.walkColor);
      expect(AppTheme.stepColor(null), AppTheme.walkColor);
    });

    test('the product palette is green / red / yellow', () {
      expect(AppTheme.modeColor(TransportMode.rail), AppTheme.railColor);
      expect(AppTheme.modeColor(TransportMode.bus), AppTheme.busColor);
      expect(AppTheme.modeColor(TransportMode.louage), AppTheme.louageColor);
      expect(AppTheme.modeColor(TransportMode.unknown), AppTheme.unknownColor);

      // Distinct hues, so the three categories never look alike.
      final colors = {
        AppTheme.railColor,
        AppTheme.busColor,
        AppTheme.louageColor,
      };
      expect(colors, hasLength(3));
    });
  });
}

/// Small shim so the fixtures above can be pasted as raw JSON strings.
Map<String, dynamic> jsonDecodeCompat(String source) =>
    jsonDecode(source) as Map<String, dynamic>;

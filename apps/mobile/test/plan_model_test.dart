import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:latlong2/latlong.dart';

import 'package:bledi_app/data/models/plan.dart';

String fixture(String name) =>
    File('test/fixtures/route-plan/$name').readAsStringSync();

void main() {
  group('PlanResponse parsing (recorded /route/plan fixtures)', () {
    test('missing geometry_complete defaults to false', () {
      final response = PlanResponse.fromJson(
        jsonDecodeMap(
          '{"itineraries":[{"id":"x","duration_min":10,"legs":[]}]}',
        ),
      );
      expect(response.primary, isNotNull);
      expect(response.primary!.geometryComplete, isFalse);
    });

    test('G01: complete metro route parses with geometry and first wait', () {
      final response = PlanResponse.fromJson(
        jsonDecodeMap(fixture('G01.json')),
      );
      expect(response.hasError, isFalse);
      expect(response.itineraries, hasLength(1));

      final it = response.itineraries.single;
      expect(it.geometryComplete, isTrue);
      expect(it.gapCount, 0);
      expect(it.hasAnyGeometry, isTrue);
      expect(it.estimated, isFalse);
      expect(it.firstBoardingWaitMin, 7.0);

      // The walk leads to the first boarding stop, not the trip destination.
      final steps = it.displaySteps;
      expect(steps.first.isWalk, isTrue);
      expect(steps.first.targetFor(steps, 0), 'TUNIS MARINE NORD');

      // 18 raw legs group into fewer display steps, preserving every hop.
      expect(it.legs.length, 18);
      expect(steps.length, lessThan(18));
      final rawRides = it.legs.where((l) => l.isRide).length;
      final displayRideStops = steps
          .where((s) => s.isRide)
          .fold(0, (sum, s) => sum + s.stops);
      expect(
        displayRideStops,
        rawRides,
        reason: 'grouping merges hops but must not drop any',
      );

      // Backend per-leg durations are exposed (not straight-line estimates).
      final firstRide = it.legs.firstWhere((l) => l.isRide);
      expect(firstRide.durationMin, 25.4);
      expect(firstRide.waitMin, 7.0);

      expect(it.milestones, isNotEmpty);
      expect(it.allPoints, isNotEmpty);
      expect(it.transfers, 0); // single mode (metro)
    });

    test(
      'R05: incomplete geometry surfaces gaps and keeps the walk target',
      () {
        final response = PlanResponse.fromJson(
          jsonDecodeMap(fixture('R05.json')),
        );
        final it = response.itineraries.single;

        expect(it.geometryComplete, isFalse);
        expect(it.gapCount, 3);
        expect(it.firstBoardingWaitMin, 10.0);

        final steps = it.displaySteps;
        expect(steps.length, 3); // walk, ride, walk
        expect(steps[0].isWalk, isTrue);
        // A non-last walk targets the NEXT boarding stop.
        expect(steps[0].targetFor(steps, 0), 'Tunis - Moncef Bey');
        expect(steps[1].isRide, isTrue);
        expect(steps[1].fromName, 'Tunis - Moncef Bey');
        expect(steps[1].toName, 'Sousse - Al Lawajat (Taffala)');
        // Backend duration is used, not estimated.
        expect(steps[1].durationMin, 79.7);
        expect(steps[1].waitMin, 10.0);
        // The last walk targets the final destination (not the boarding stop).
        expect(steps[2].isWalk, isTrue);
        expect(steps[2].targetFor(steps, 2), isNotNull);
        expect(steps[2].targetFor(steps, 2), isNot('Tunis - Moncef Bey'));
      },
    );

    test(
      'R08: incomplete louage route parses with gaps and backend duration',
      () {
        final response = PlanResponse.fromJson(
          jsonDecodeMap(fixture('R08.json')),
        );
        final it = response.itineraries.single;
        expect(it.geometryComplete, isFalse);
        expect(it.gapCount, 3);
        expect(it.firstBoardingWaitMin, 10.0);
        final ride = it.legs.firstWhere((l) => l.isRide);
        expect(ride.durationMin, 150.3);
        expect(it.displaySteps.where((s) => s.isRide), isNotEmpty);
      },
    );

    test('options cap at three and primary is the first', () {
      final it = PlanItinerary(
        id: 'a',
        durationMin: 10,
        legs: const [],
        geometryComplete: true,
      );
      final response = PlanResponse(itineraries: [it, it, it, it]);
      expect(response.options, hasLength(3));
      expect(response.primary?.id, 'a');
    });

    test('an error envelope is surfaced', () {
      final response = PlanResponse.fromJson(
        jsonDecodeMap('{"error": "No route", "itineraries": []}'),
      );
      expect(response.hasError, isTrue);
      expect(response.primary, isNull);
    });
  });

  group('unknown values never become fabricated numbers', () {
    test('a leg without duration_min stays null (UI shows unknown)', () {
      final leg = PlanLeg.fromJson({
        'type': 'ride',
        'from': {'lat': 36.8, 'lon': 10.1},
        'to': {'lat': 36.9, 'lon': 10.2},
        'mode': 'bus',
        'line': 'bus_1',
      });
      expect(leg.durationMin, isNull);
      expect(leg.waitMin, isNull);
    });

    test('estimated is honoured when the API says true', () {
      final it = PlanItinerary(
        id: 'x',
        durationMin: 10,
        estimated: true,
        legs: const [],
      );
      expect(it.estimated, isTrue);
    });
  });

  group('display step targets', () {
    PlanLeg ride(String from, String to, {String line = 'bus_1'}) => PlanLeg(
      type: 'ride',
      from: const LatLng(36.8, 10.1),
      to: const LatLng(36.9, 10.2),
      fromName: from,
      toName: to,
      line: line,
      mode: 'bus',
      durationMin: 10,
    );

    PlanLeg walk(String toName) => PlanLeg(
      type: 'walk',
      from: const LatLng(36.8, 10.1),
      to: const LatLng(36.85, 10.15),
      toName: toName,
      durationMin: 2,
    );

    test('a middle walk targets the next boarding stop', () {
      final it = PlanItinerary(
        id: 'x',
        durationMin: 30,
        legs: [
          walk('Boarding A'),
          ride('Boarding A', 'Destination'),
          walk('Final'),
        ],
      );
      final steps = it.displaySteps;
      expect(steps[0].targetFor(steps, 0), 'Boarding A');
      expect(steps[1].targetFor(steps, 1), 'Destination');
      expect(steps[2].targetFor(steps, 2), 'Final');
    });

    test('two continuing same-line rides merge into one step', () {
      final it = PlanItinerary(
        id: 'x',
        durationMin: 30,
        legs: [
          ride('A', 'B', line: 'bus_1'),
          ride('B', 'C', line: 'bus_1'),
          ride('C', 'D', line: 'bus_1'),
        ],
      );
      final steps = it.displaySteps;
      expect(steps.where((s) => s.isRide), hasLength(1));
      expect(steps.first.stops, 3);
      expect(steps.first.toName, 'D');
    });

    test('a line change does not merge', () {
      final it = PlanItinerary(
        id: 'x',
        durationMin: 30,
        legs: [
          ride('A', 'B', line: 'bus_1'),
          ride('B', 'C', line: 'bus_2'),
        ],
      );
      final steps = it.displaySteps;
      expect(steps.where((s) => s.isRide), hasLength(2));
    });
  });

  group('geometry gaps never become straight lines', () {
    PlanLeg ride(String fromId, String toId, {List<List<double>>? geometry}) =>
        PlanLeg(
          type: 'ride',
          from: const LatLng(36.8, 10.1),
          to: const LatLng(36.9, 10.2),
          fromId: fromId,
          toId: toId,
          mode: 'bus',
          line: 'bus_1',
          durationMin: 10,
          geometry: geometry == null
              ? const <LatLng>[]
              : geometry.map((p) => LatLng(p[0], p[1])).toList(),
        );

    test('degraded /route/plan: no straight line across a gap, notice exposed', () {
      final it = PlanResponse.fromJson(
        jsonDecodeMap(fixture('degraded_gap.json')),
      ).itineraries.single;

      expect(it.geometryComplete, isFalse);
      expect(it.legs, hasLength(4));

      // Three of the four legs are gaps (no geometry); only the one carrying a
      // geometry is drawable. The map skips the gap legs, so it never fabricates
      // a straight segment across them.
      expect(it.drawableLegs, hasLength(1));
      expect(it.legs.length - it.drawableLegs.length, 3);
      for (final leg in it.drawableLegs) {
        expect(leg.geometry.length, greaterThanOrEqualTo(2));
      }

      // The completeness flag + gap count are what drive the UI notice.
      expect(it.geometryComplete, isFalse);
      expect(it.gapCount, greaterThan(0));
    });

    test('when every leg has geometry, drawableLegs equals the legs', () {
      final it = PlanItinerary(
        id: 'x',
        durationMin: 20,
        geometryComplete: false, // flag is independent; every leg has geometry
        legs: [
          ride(
            'A',
            'B',
            geometry: [
              [36.8, 10.1],
              [36.85, 10.15],
            ],
          ),
          ride(
            'B',
            'C',
            geometry: [
              [36.85, 10.15],
              [36.9, 10.2],
            ],
          ),
        ],
      );
      expect(it.drawableLegs, hasLength(2));
      expect(
        it.geometryComplete,
        isFalse,
      ); // flag is independent; legs all have geom
    });
  });

  group('toJson/fromJson round trip keeps every leg field', () {
    void expectLegRoundTrips(PlanLeg leg) {
      final back = PlanLeg.fromJson(leg.toJson());
      expect(back.type, leg.type);
      expect(back.from.latitude, leg.from.latitude);
      expect(back.from.longitude, leg.from.longitude);
      expect(back.to.latitude, leg.to.latitude);
      expect(back.to.longitude, leg.to.longitude);
      expect(back.geometry.length, leg.geometry.length);
      for (var i = 0; i < leg.geometry.length; i++) {
        expect(back.geometry[i].latitude, leg.geometry[i].latitude);
        expect(back.geometry[i].longitude, leg.geometry[i].longitude);
      }
      expect(back.toName, leg.toName);
      expect(back.fromName, leg.fromName);
      expect(back.line, leg.line);
      expect(back.mode, leg.mode);
      expect(back.durationMin, leg.durationMin);
      expect(back.waitMin, leg.waitMin);
      expect(back.distanceMeters, leg.distanceMeters);
      expect(back.label, leg.label);
      expect(back.fromId, leg.fromId);
      expect(back.toId, leg.toId);
      expect(back.needsGeometry, leg.needsGeometry);
    }

    test(
      'G01: every leg round-trips with geometry length and points intact',
      () {
        final it = PlanResponse.fromJson(jsonDecodeMap(fixture('G01.json')))
            .itineraries
            .single;
        expect(it.legs, isNotEmpty);
        for (final leg in it.legs) {
          expectLegRoundTrips(leg);
        }
        final gap = it.legs.firstWhere((l) => l.geometry.isEmpty);
        expect(PlanLeg.fromJson(gap.toJson()).geometry, isEmpty);
        final drawn = it.legs.firstWhere((l) => l.geometry.length >= 2);
        expect(
          PlanLeg.fromJson(drawn.toJson()).geometry,
          hasLength(drawn.geometry.length),
        );
      },
    );

    test('degraded_gap: every leg round-trips and gaps stay empty', () {
      final it = PlanResponse.fromJson(
        jsonDecodeMap(fixture('degraded_gap.json')),
      ).itineraries.single;
      expect(it.legs, isNotEmpty);
      for (final leg in it.legs) {
        expectLegRoundTrips(leg);
      }
      final gaps = it.legs.where((l) => l.geometry.isEmpty).toList();
      final drawn = it.legs.where((l) => l.geometry.length >= 2).toList();
      expect(gaps, isNotEmpty);
      expect(drawn, isNotEmpty);
      for (final gap in gaps) {
        expect(PlanLeg.fromJson(gap.toJson()).geometry, isEmpty);
      }
      for (final leg in drawn) {
        final back = PlanLeg.fromJson(leg.toJson());
        expect(back.geometry, hasLength(leg.geometry.length));
        expect(back.geometry.first, leg.geometry.first);
        expect(back.geometry.last, leg.geometry.last);
      }
    });
  });
}

Map<String, dynamic> jsonDecodeMap(String source) =>
    jsonDecode(source) as Map<String, dynamic>;

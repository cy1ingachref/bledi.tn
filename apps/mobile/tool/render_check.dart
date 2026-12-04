// A CLI diagnostic, not app code: printing to stdout is the entire point, so
// avoid_print does not apply. Also fixes the prefer_is_empty hint.
//
// Run: dart run tool/render_check.dart --dart-define=BLED_API_BASE=<backend>
//
// Decodes a live /route/plan payload through the same model the map widgets
// use and prints what would be drawn. Exits non-zero if the route would not
// render usefully. Useful because the map itself is a canvas behind shadow DOM,
// which resists assertion from outside the app.
// ignore_for_file: avoid_print, prefer_is_empty

// Render check: feed a REAL captured /route/plan payload (with geometry)
// through the Dart model and print what the map would draw.
//
// The browser UI is a canvas behind shadow DOM, so asserting on it is brittle.
// This exercises the same decoding and derivation the widgets call, against a
// payload captured from the live backend, so the numbers below are the real ones.
//
// Run: dart run tool/render_check.dart
import 'dart:convert';
import 'dart:io';

import 'package:bledi_app/data/models/plan.dart';

Future<void> main() async {
  final payload = await _fetch();
  final response = PlanResponse.fromJson(payload);
  if (response.hasError) {
    print('backend error: ${response.error}');
    exit(1);
  }
  final it = response.primary;
  if (it == null) {
    print('no itinerary in response');
    exit(1);
  }

  final drawable = it.drawableLegs;
  print('legs                : ${it.legs.length}');
  print('legs with geometry  : ${drawable.length}');
  print(
    'geometry points     : '
    '${drawable.fold<int>(0, (a, l) => a + l.geometry.length)}',
  );
  print('geometryComplete    : ${it.geometryComplete}');
  print('gaps                : ${it.gapCount}');
  print('estimated           : ${it.estimated}');
  print(
    'firstBoardingWait   : '
    '${it.firstBoardingWaitMin?.toString() ?? 'null'}',
  );

  final path = it.allPoints;
  print('allPoints pts       : ${path.length}');
  var dupes = 0;
  for (var i = 1; i < path.length; i++) {
    if (path[i] == path[i - 1]) dupes++;
  }
  print('duplicate joints    : $dupes');

  final ms = it.milestones;
  print('milestones          : ${ms.length}');

  // Legs the map must skip: no polyline is drawn for them (never a straight
  // line across a gap), so they appear as breaks, not fabrications.
  final gaps = it.legs.where((l) => l.geometry.length < 2).length;
  print('legs skipped (gap)  : $gaps');

  final ok = drawable.isNotEmpty && dupes == 0 && path.length > 2;
  print(ok ? '\nRENDER CHECK PASS' : '\nRENDER CHECK FAILED');
  exit(ok ? 0 : 1);
}

Future<Map<String, dynamic>> _fetch() async {
  const base = String.fromEnvironment(
    'BLED_API_BASE',
    defaultValue: 'http://127.0.0.1:8000',
  );
  final uri = Uri.parse(
    '$base/api/v1/route/plan'
    '?start_lat=36.8078&start_lon=10.1815'
    '&end_lat=34.7406&end_lon=10.7603',
  );
  final request = await HttpClient().getUrl(uri);
  final response = await request.close();
  final body = await response.transform(utf8.decoder).join();
  return json.decode(body) as Map<String, dynamic>;
}

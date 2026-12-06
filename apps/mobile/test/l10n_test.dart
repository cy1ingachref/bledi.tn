import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

/// The l10n files the app ships (read directly from disk: `flutter test` runs
/// with the package root as CWD).
const Map<String, String> _locales = {
  'en': 'assets/l10n/en.json',
  'fr': 'assets/l10n/fr.json',
  'ar': 'assets/l10n/ar.json',
};

Map<String, dynamic> _load(String path) =>
    jsonDecode(File(path).readAsStringSync()) as Map<String, dynamic>;

void main() {
  // The keys TransportModeL10n.tr() looks up, one per TransportMode. A
  // missing key would make the map/panel fall back to the raw enum name.
  const modeKeys = [
    'rail',
    'metro',
    'tram',
    'bus',
    'louage',
    'walk',
    'unknown',
  ];

  // Strings added for the /route/plan migration (panel + settings hint).
  const migrationKeys = [
    'boarding_wait',
    'estimated',
    'geometry_incomplete',
    'backend_url_hint',
  ];

  // M2b: routing progress and state-specific localized errors.
  const routingKeys = [
    'routing_progress',
    'route_error_timeout',
    'route_error_offline',
    'route_error_server',
    'route_error_invalid',
    'route_error_generic',
    'route_error_rate_limited',
    'retry',
  ];

  test('tram is translated in all three locales', () {
    for (final entry in _locales.entries) {
      expect(
        _load(entry.value).containsKey('tram'),
        isTrue,
        reason: '${entry.key}.json is missing the "tram" key',
      );
    }
  });

  test('every TransportMode l10n key exists in en, fr and ar', () {
    for (final entry in _locales.entries) {
      final map = _load(entry.value);
      for (final key in modeKeys) {
        expect(
          map.containsKey(key),
          isTrue,
          reason: '${entry.key}.json is missing the TransportMode key "$key"',
        );
      }
    }
  });

  test('the migration-added strings exist in all three locales', () {
    for (final key in migrationKeys) {
      for (final entry in _locales.entries) {
        expect(
          _load(entry.value).containsKey(key),
          isTrue,
          reason: '${entry.key}.json is missing "$key"',
        );
      }
    }
  });

  test('routing progress and error keys exist in all three locales', () {
    for (final key in routingKeys) {
      for (final entry in _locales.entries) {
        final value = _load(entry.value)[key];
        expect(
          value,
          isA<String>(),
          reason: '${entry.key}.json missing "$key"',
        );
        expect((value as String).trim(), isNotEmpty);
      }
    }
  });

  test(
    'all three locales are valid JSON objects with the same top-level keys',
    () {
      final keys = <String>{
        for (final entry in _locales.entries) ..._load(entry.value).keys,
      };
      expect(keys, isNotEmpty);
      for (final entry in _locales.entries) {
        final map = _load(entry.value);
        for (final key in keys) {
          // Every locale must at least define the shared surface; a missing key
          // would silently fall back to the key name in the UI.
          expect(
            map.containsKey(key),
            isTrue,
            reason: '${entry.key}.json missing "$key"',
          );
        }
      }
    },
  );
}

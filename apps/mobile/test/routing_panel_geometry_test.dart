import 'dart:convert';
import 'dart:io';

import 'package:easy_localization/easy_localization.dart';
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:bledi_app/data/models/plan.dart';
import 'package:bledi_app/features/routing/routing_panel.dart';
import 'package:bledi_app/providers/providers.dart';

class _ReadyRoutingNotifier extends RoutingNotifier {
  @override
  RoutingResult build() {
    final json = jsonDecode(
      File('test/fixtures/route-plan/R05.json').readAsStringSync(),
    ) as Map<String, dynamic>;
    return RoutingResult(
      status: RoutingStatus.ready,
      itinerary: PlanResponse.fromJson(json).primary,
    );
  }
}

void main() {
  testWidgets('a geometry-gapped ready itinerary shows the notice', (
    tester,
  ) async {
    final fr = jsonDecode(
      File('assets/l10n/fr.json').readAsStringSync(),
    ) as Map<String, dynamic>;
    await tester.pumpWidget(
      EasyLocalization(
        supportedLocales: const [Locale('ar'), Locale('fr'), Locale('en')],
        path: 'assets/l10n',
        fallbackLocale: const Locale('fr'),
        startLocale: const Locale('fr'),
        child: Builder(
          builder: (context) => MaterialApp(
            localizationsDelegates: [
              ...EasyLocalization.of(context)!.delegates,
              GlobalMaterialLocalizations.delegate,
              GlobalWidgetsLocalizations.delegate,
              GlobalCupertinoLocalizations.delegate,
            ],
            supportedLocales: EasyLocalization.of(context)!.supportedLocales,
            home: ProviderScope(
              overrides: [
                routingProvider.overrideWith(_ReadyRoutingNotifier.new),
              ],
              child: const RoutingPanel(),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text(fr['geometry_incomplete']! as String), findsOneWidget);
  });
}

import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:easy_localization/easy_localization.dart';
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:bledi_app/features/routing/routing_panel.dart';
import 'package:bledi_app/providers/providers.dart';

class _TimeoutRoutingNotifier extends RoutingNotifier {
  @override
  RoutingResult build() => const RoutingResult(
    status: RoutingStatus.timeout,
    errorMessage: 'route_error_timeout',
  );
}

void main() {
  testWidgets('Arabic RTL routing panel shows localized error and retry', (
    tester,
  ) async {
    final ar = jsonDecode(
      File('assets/l10n/ar.json').readAsStringSync(),
    ) as Map<String, dynamic>;

    await tester.pumpWidget(
      EasyLocalization(
        supportedLocales: const [Locale('ar'), Locale('fr'), Locale('en')],
        path: 'assets/l10n',
        fallbackLocale: const Locale('fr'),
        startLocale: const Locale('ar'),
        child: Builder(
          builder: (context) => MaterialApp(
            localizationsDelegates: [
              ...EasyLocalization.of(context)!.delegates,
              GlobalMaterialLocalizations.delegate,
              GlobalWidgetsLocalizations.delegate,
              GlobalCupertinoLocalizations.delegate,
            ],
            supportedLocales: EasyLocalization.of(context)!.supportedLocales,
            home: Directionality(
              textDirection: ui.TextDirection.rtl,
              child: ProviderScope(
                overrides: [
                  routingProvider.overrideWith(_TimeoutRoutingNotifier.new),
                ],
                child: const RoutingPanel(),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();

    final panelContext = tester.element(find.byType(RoutingPanel));
    expect(Directionality.of(panelContext), ui.TextDirection.rtl);
    expect(find.text(ar['route_error_timeout']! as String), findsOneWidget);
    expect(find.text(ar['retry']! as String), findsOneWidget);
  });
}

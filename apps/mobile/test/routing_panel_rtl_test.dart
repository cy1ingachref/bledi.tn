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

class _RateLimitedRoutingNotifier extends RoutingNotifier {
  @override
  RoutingResult build() => const RoutingResult(
    status: RoutingStatus.rateLimited,
    errorMessage: 'route_error_rate_limited',
    retryAfterSeconds: 2,
  );
}

Future<void> _pumpPanel(
  WidgetTester tester,
  RoutingNotifier Function() notifier, {
  Locale locale = const Locale('fr'),
}) async {
  await tester.pumpWidget(
    EasyLocalization(
      supportedLocales: const [Locale('ar'), Locale('fr'), Locale('en')],
      path: 'assets/l10n',
      fallbackLocale: const Locale('fr'),
      startLocale: locale,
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
            overrides: [routingProvider.overrideWith(notifier)],
            child: const RoutingPanel(),
          ),
        ),
      ),
    ),
  );
  await tester.pumpAndSettle();
  await tester.pump();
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

  testWidgets('Retry-After disables Retry until the delay elapses', (
    tester,
  ) async {
    final fr = jsonDecode(
      File('assets/l10n/fr.json').readAsStringSync(),
    ) as Map<String, dynamic>;
    await _pumpPanel(tester, _RateLimitedRoutingNotifier.new);

    final retryText = fr['retry']! as String;
    Finder button() => find.ancestor(
      of: find.text(retryText),
      matching: find.byType(FilledButton),
    );
    expect(button(), findsOneWidget);
    expect(tester.widget<FilledButton>(button()).onPressed, isNull);

    await tester.pump(const Duration(seconds: 2));
    await tester.pumpAndSettle();
    expect(tester.widget<FilledButton>(button()).onPressed, isNotNull);
  });
}

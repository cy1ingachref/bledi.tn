import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:dio/dio.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:bledi_app/core/constants.dart';
import 'package:bledi_app/core/utils/state.dart';
import 'package:bledi_app/data/datasources/api_client.dart';
import 'package:bledi_app/data/models/plan.dart';
import 'package:bledi_app/data/repositories/routing_repository.dart';
import 'package:bledi_app/providers/providers.dart';

class _FakeRoutingRepository extends RoutingRepository {
  _FakeRoutingRepository() : super(RoutingDataSource(ApiClient()));

  final List<Completer<PlanResponse>> _pending = [];
  final List<CancelToken?> tokens = [];
  Object? failure;

  @override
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
  }) {
    tokens.add(cancelToken);
    final failure = this.failure;
    if (failure != null) return Future.error(failure);
    final completer = Completer<PlanResponse>();
    _pending.add(completer);
    return completer.future;
  }

  void complete(int index, PlanResponse response) =>
      _pending[index].complete(response);
}

PlanItinerary _itinerary(String id) {
  final json = jsonDecode(
    File('test/fixtures/route-plan/G01.json').readAsStringSync(),
  ) as Map<String, dynamic>;
  return PlanResponse.fromJson(json).primary!.copyWith(id: id);
}

ProviderContainer _containerWith(_FakeRoutingRepository repo) {
  final container = ProviderContainer(
    overrides: [routingRepositoryProvider.overrideWithValue(repo)],
  );
  container.read(routeSelectionProvider.notifier)
    ..setOrigin(const MapPoint(lat: 36.8, lon: 10.18))
    ..setDestination(const MapPoint(lat: 34.0, lon: 9.0));
  return container;
}

void main() {
  test('request timeout is 30 seconds', () {
    expect(AppConstants.requestTimeout, const Duration(seconds: 30));
  });

  test(
    'a stale request resolving last cannot overwrite the newer result',
    () async {
      final repo = _FakeRoutingRepository();
      final container = _containerWith(repo);
      addTearDown(container.dispose);
      final notifier = container.read(routingProvider.notifier);

      final first = notifier.routeCurrentSelection();
      final second = notifier.routeCurrentSelection();
      repo.complete(1, PlanResponse(itineraries: [_itinerary('second')]));
      expect(await second, isTrue);

      repo.complete(0, PlanResponse(itineraries: [_itinerary('first')]));
      expect(await first, isFalse);
      expect(container.read(routingProvider).itinerary?.id, 'second');
      expect(repo.tokens.first?.isCancelled, isTrue);
    },
  );

  test(
    'progress appears after three seconds while a request is pending',
    () async {
      final repo = _FakeRoutingRepository();
      final container = _containerWith(repo);
      addTearDown(container.dispose);
      final notifier = container.read(routingProvider.notifier);

      final pending = notifier.routeCurrentSelection();
      expect(container.read(routingProvider).showProgress, isFalse);
      await Future<void>.delayed(const Duration(milliseconds: 3100));
      expect(container.read(routingProvider).showProgress, isTrue);

      repo.complete(0, PlanResponse(itineraries: [_itinerary('done')]));
      expect(await pending, isTrue);
      expect(container.read(routingProvider).showProgress, isFalse);
    },
  );

  test(
    'transport and parse failures map to distinct localized state keys',
    () async {
      final cases = <Object, (RoutingStatus, String)>{
        ApiException('raw English timeout detail', kind: ApiErrorKind.timeout):
            (RoutingStatus.timeout, 'route_error_timeout'),
        ApiException('raw English offline detail', kind: ApiErrorKind.offline):
            (RoutingStatus.offline, 'route_error_offline'),
        ApiException('raw English server detail', kind: ApiErrorKind.server): (
          RoutingStatus.error,
          'route_error_server',
        ),
        ApiException('raw English invalid detail', kind: ApiErrorKind.invalid):
            (RoutingStatus.invalid, 'route_error_invalid'),
      };

      for (final MapEntry(:key, :value) in cases.entries) {
        final repo = _FakeRoutingRepository()..failure = key;
        final container = _containerWith(repo);
        final notifier = container.read(routingProvider.notifier);
        expect(await notifier.routeCurrentSelection(), isFalse);
        final result = container.read(routingProvider);
        expect(result.status, value.$1);
        expect(result.errorMessage, value.$2);
        expect(result.errorMessage, isNot(contains('raw English')));
        expect(result.canRetry, isTrue);
        container.dispose();
      }
    },
  );
}

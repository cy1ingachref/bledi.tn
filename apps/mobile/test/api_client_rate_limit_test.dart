import 'dart:convert';
import 'dart:typed_data';

import 'package:dio/dio.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:bledi_app/data/datasources/api_client.dart';

class _StubAdapter implements HttpClientAdapter {
  _StubAdapter(this.status, this.retryAfter);

  final int status;
  final String? retryAfter;

  @override
  Future<ResponseBody> fetch(
    RequestOptions options,
    Stream<Uint8List>? requestStream,
    Future<void>? cancelFuture,
  ) async {
    final headers = <String, List<String>>{
      Headers.contentTypeHeader: ['application/json'],
    };
    if (retryAfter != null) headers['retry-after'] = [retryAfter!];
    return ResponseBody.fromString(
      jsonEncode({'detail': 'slow down'}),
      status,
      headers: headers,
    );
  }

  @override
  void close({bool force = false}) {}
}

ApiClient _clientFor(int status, String? retryAfter) => ApiClient(
  dio: Dio()..httpClientAdapter = _StubAdapter(status, retryAfter),
  baseUrl: 'http://test.invalid',
);

void main() {
  test(
    '429 with Retry-After seconds maps to rateLimited with a capped delay',
    () async {
      for (final MapEntry(:key, :value) in {'5': 5, '120': 60}.entries) {
        final client = _clientFor(429, key);
        await expectLater(
          client.getJson('/route/plan'),
          throwsA(
            isA<ApiException>()
                .having((e) => e.statusCode, 'status', 429)
                .having((e) => e.kind, 'kind', ApiErrorKind.rateLimited)
                .having((e) => e.retryAfterSeconds, 'delay', value),
          ),
        );
      }
    },
  );

  test('429 without Retry-After has zero delay', () async {
    final client = _clientFor(429, null);
    await expectLater(
      client.getJson('/route/plan'),
      throwsA(
        isA<ApiException>()
            .having((e) => e.kind, 'kind', ApiErrorKind.rateLimited)
            .having((e) => e.retryAfterSeconds, 'delay', 0),
      ),
    );
  });

  test('other 4xx responses keep the invalid mapping', () async {
    final client = _clientFor(400, '5');
    await expectLater(
      client.getJson('/route/plan'),
      throwsA(
        isA<ApiException>()
            .having((e) => e.kind, 'kind', ApiErrorKind.invalid)
            .having((e) => e.retryAfterSeconds, 'delay', 0),
      ),
    );
  });
}

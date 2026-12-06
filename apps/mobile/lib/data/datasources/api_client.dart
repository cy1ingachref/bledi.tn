import 'dart:async';

import 'package:dio/dio.dart';

import '../../core/constants.dart';

/// Machine-readable failure category. The UI maps these to localized strings;
/// raw exception text is never shown.
enum ApiErrorKind { timeout, offline, server, invalid, unknown, rateLimited }

/// Thrown for any failed API interaction.
///
/// [message] is diagnostic only (logs/tests). The UI uses [kind] and selection
/// keys, never this text.
class ApiException implements Exception {
  const ApiException(
    this.message, {
    this.statusCode,
    this.source,
    this.kind = ApiErrorKind.unknown,
    this.retryAfterSeconds = 0,
  });

  final String message;
  final int? statusCode;
  final ApiErrorKind kind;

  /// Parsed `Retry-After` (seconds, capped at 60) for HTTP 429 only.
  final int retryAfterSeconds;

  /// The backend's `source` discriminator (e.g. `local-router`), when present.
  final String? source;

  bool get isNotFound => statusCode == 404;
  bool get isServerError =>
      (statusCode ?? 0) >= 500 || kind == ApiErrorKind.server;

  @override
  String toString() => 'ApiException($kind, $statusCode): $message';
}

/// Configures and owns the single [Dio] instance used by the app.
class ApiClient {
  ApiClient({Dio? dio, String? baseUrl})
    : _dio = dio ?? Dio(),
      baseUrl = baseUrl ?? AppConstants.apiBaseUrl {
    _dio.options
      ..baseUrl = this.baseUrl
      ..connectTimeout = AppConstants.requestTimeout
      ..receiveTimeout = AppConstants.requestTimeout
      ..sendTimeout = AppConstants.requestTimeout
      ..headers = {
        'Accept': 'application/json',
        'Content-Type': 'application/json',
      }
      // We map non-2xx into ApiException ourselves so error handling is
      // uniform across repositories.
      ..validateStatus = (status) => status != null && status < 400;

    _dio.interceptors.add(
      InterceptorsWrapper(
        onError: (error, handler) {
          handler.next(error); // mapped in _guard below
        },
      ),
    );
  }

  final Dio _dio;
  final String baseUrl;

  Dio get dio => _dio;

  /// Runs [action], converting Dio transport failures into [ApiException] with
  /// a human-readable message.
  Future<T> _guard<T>(Future<T> Function() action) async {
    try {
      return await action();
    } on DioException catch (e) {
      throw _mapError(e);
    } on ApiException {
      rethrow;
    } catch (e) {
      throw ApiException('Unexpected error: $e', kind: ApiErrorKind.unknown);
    }
  }

  /// HTTP-date Retry-After values are not parsed; only integer seconds are,
  /// clamped to [0, 60]. Missing/invalid headers mean no delay.
  static int _retryAfterSeconds(DioException e) {
    final values = e.response?.headers['retry-after'];
    if (values == null || values.isEmpty) return 0;
    return (int.tryParse(values.first.trim()) ?? 0).clamp(0, 60);
  }

  ApiException _mapError(DioException e) {
    final status = e.response?.statusCode;
    final data = e.response?.data;

    // Only 429 is special-cased; all other 4xx responses keep their existing
    // mapping below.
    if (status == 429) {
      return ApiException(
        'transport=${e.type} status=429',
        statusCode: status,
        kind: ApiErrorKind.rateLimited,
        retryAfterSeconds: _retryAfterSeconds(e),
      );
    }

    // The backend returns 200 with {"error": "..."} for routing failures, and
    // a JSON {"detail": "..."} body for HTTPException cases.
    String? detail;
    if (data is Map<String, dynamic>) {
      final d = data['detail'] ?? data['error'];
      if (d is String) detail = d;
      final src = data['source'];
      if (src is String) {
        return ApiException(
          detail ?? 'Request failed',
          source: src,
          kind: (status ?? 0) >= 500
              ? ApiErrorKind.server
              : ApiErrorKind.invalid,
        );
      }
    } else if (data is String && data.isNotEmpty) {
      detail = data.length > 200 ? '${data.substring(0, 200)}…' : data;
    }

    final kind = switch (e.type) {
      DioExceptionType.connectionTimeout ||
      DioExceptionType.sendTimeout ||
      DioExceptionType.receiveTimeout => ApiErrorKind.timeout,
      DioExceptionType.connectionError ||
      DioExceptionType.badCertificate => ApiErrorKind.offline,
      DioExceptionType.cancel => ApiErrorKind.unknown,
      _ =>
        (status ?? 0) >= 500
            ? ApiErrorKind.server
            : (e.response != null
                  ? ApiErrorKind.invalid
                  : ApiErrorKind.unknown),
    };

    return ApiException(
      'transport=${e.type} status=${status ?? 'none'}',
      statusCode: status,
      kind: kind,
    );
  }

  /// GET [path] returning decoded JSON, with [query] appended.
  ///
  /// Throws [ApiException] on transport failure or non-2xx status.
  Future<dynamic> getJson(
    String path, {
    Map<String, dynamic>? query,
    CancelToken? cancelToken,
  }) {
    return _guard(() async {
      final cleaned = <String, dynamic>{};
      query?.forEach((key, value) {
        if (value != null) cleaned[key] = value;
      });

      final response = await _dio.get<dynamic>(
        path,
        queryParameters: cleaned.isEmpty ? null : cleaned,
        cancelToken: cancelToken,
      );
      return response.data;
    });
  }

  void close() => _dio.close(force: true);
}

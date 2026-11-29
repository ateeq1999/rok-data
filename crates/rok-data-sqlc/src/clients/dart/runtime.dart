import 'dart:async';
import 'dart:convert';
import 'dart:math' show Random;
import 'dart:typed_data';

import 'package:http/http.dart' as http;

/// A broken validation rule of one field, as the API reports it.
final class FieldIssue {
  /// An issue of `code`, described by `message`.
  const FieldIssue({
    required this.code,
    required this.message,
    this.params = const {},
  });

  /// The rule that was broken, such as `length`.
  final String code;

  /// What is wrong, for people.
  final String message;

  /// The rule's parameters, such as `{"min": 8}`.
  final Map<String, Object?> params;

  @override
  String toString() => message;
}

/// What every failed call throws: an answer that is not a success, a
/// request that never reached the API (`status` 0, `code`
/// `network_error` or `timeout`), or a success whose body the client
/// cannot read (`code` `invalid_response`).
final class ApiException implements Exception {
  /// A failure of `status`, with the API's `code` and `message`.
  const ApiException(
    this.status,
    this.code,
    this.message, {
    this.details = const {},
    this.idempotencyKey,
  });

  /// The HTTP status, or 0 when no answer came.
  final int status;

  /// A code for programs, such as `VALIDATION_FAILED` or `network_error`.
  final String code;

  /// A message for people.
  final String message;

  /// The broken rules of a rejected body (a `422`), by field path; empty
  /// otherwise.
  final Map<String, List<FieldIssue>> details;

  /// The `Idempotency-Key` the failed call sent, when its operation takes
  /// one. A retry passes it again
  /// (`RequestOptions(idempotencyKey: e.idempotencyKey)`), and the API
  /// answers it with the first request's answer instead of running the
  /// request twice.
  final String? idempotencyKey;

  /// Whether the API rejected the body's fields: [details] says which.
  bool get isValidation => details.isNotEmpty;

  /// Whether the API refused the credential (or its absence).
  bool get isUnauthorized => status == 401;

  /// The issues of the field at `path`, such as `email`.
  List<FieldIssue> issuesOf(String path) => details[path] ?? const [];

  @override
  String toString() => 'ApiException($status, $code): $message';
}

/// Where the client finds the session's credential, and what it does
/// when the API rejects it. A Flutter app implements it on its session
/// store, or builds one from two functions.
abstract interface class Session {
  /// A session read through `token`, ended through `onExpired`.
  factory Session({
    required FutureOr<String?> Function() token,
    FutureOr<void> Function(String token)? onExpired,
  }) = _CallbackSession;

  /// The session's bearer token, read before every operation that needs
  /// one; `null` when signed out.
  FutureOr<String?> token();

  /// The API rejected `token` (a `401` to an operation that sent it):
  /// the session it belongs to is over.
  FutureOr<void> expired(String token);
}

final class _CallbackSession implements Session {
  _CallbackSession({
    required FutureOr<String?> Function() token,
    FutureOr<void> Function(String token)? onExpired,
  }) : _token = token,
       _onExpired = onExpired;

  final FutureOr<String?> Function() _token;
  final FutureOr<void> Function(String token)? _onExpired;

  @override
  FutureOr<String?> token() => _token();

  @override
  FutureOr<void> expired(String token) => _onExpired?.call(token);
}

/// Per-call options every operation takes last.
final class RequestOptions {
  /// Options for one call.
  const RequestOptions({
    this.headers = const {},
    this.keepSession = false,
    this.timeout,
    this.idempotencyKey,
  });

  /// Extra headers, sent as they are.
  final Map<String, String> headers;

  /// A `401` here is an answer (a wrong code or password), not an
  /// expired session: the session's `expired` is not called.
  final bool keepSession;

  /// How long to wait for the answer; fails with `code` `timeout`.
  final Duration? timeout;

  /// The `Idempotency-Key` of an operation that takes one: left out, the
  /// call sends a fresh key. A retry sends the key again: the failed
  /// call's `ApiException.idempotencyKey`.
  final String? idempotencyKey;
}

final _random = Random.secure();

/// A fresh `Idempotency-Key`: a random (version 4) UUID. A call whose
/// operation takes one sends a fresh key when its options give none; make
/// one up front to send the same key with every try of one request.
String idempotencyKey() {
  final bytes = List<int>.generate(16, (_) => _random.nextInt(256));
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  final hex = [for (final byte in bytes) byte.toRadixString(16).padLeft(2, '0')]
      .join();
  return '${hex.substring(0, 8)}-${hex.substring(8, 12)}-'
      '${hex.substring(12, 16)}-${hex.substring(16, 20)}-${hex.substring(20)}';
}

/// Raw bytes sent or answered, with their media type.
final class Bytes {
  /// `data`, of `contentType`.
  const Bytes(this.data, {this.contentType = 'application/octet-stream'});

  /// The bytes.
  final Uint8List data;

  /// Their media type, such as `image/png`.
  final String contentType;
}

/// A value for a field a request may leave out: `Nullable(value)` sends
/// `value`, `Nullable(null)` sends `null` (clearing the field), and
/// leaving the argument out sends nothing (keeping it).
final class Nullable<T> {
  /// The field set to `value`.
  const Nullable(this.value);

  /// The value sent, which may be `null`.
  final T? value;
}

/// One call, as the generated operations describe it.
final class Call {
  /// `method` on `path`.
  const Call(
    this.method,
    this.path, {
    this.query = const {},
    this.headers = const {},
    this.json,
    this.bytes,
    this.secured = false,
  });

  /// `GET`, `POST`...
  final String method;

  /// The path, its parameters filled in and encoded.
  final String path;

  /// The query; `null` values are left out.
  final Map<String, Object?> query;

  /// The operation's header parameters; `null` values are left out.
  final Map<String, Object?> headers;

  /// The JSON body, if any.
  final Object? json;

  /// The raw body, if any.
  final Bytes? bytes;

  /// Whether the operation carries the bearer auth marker.
  final bool secured;
}

/// A header parameter's value as sent. `If-Match` and `If-None-Match`
/// hold entity tags, so a bare version (`3`) is quoted (`"3"`); an `ETag`
/// as the API answered it, or `*`, is sent as it is.
String _headerValue(String name, String value) {
  final tag = RegExp(
    r'^if-(none-)?match$',
    caseSensitive: false,
  ).hasMatch(name);
  final quoted = value == '*' || RegExp(r'^(W/)?"').hasMatch(value);
  return tag && !quoted ? '"$value"' : value;
}

/// Used only when the server sent no message of its own (a proxy
/// rejecting an oversized body before it reaches the API, say).
const _fallbackMessages = {
  413: 'The file is too large.',
  415: 'That file type is not supported.',
};

/// Sends the calls of one client.
final class Transport {
  /// A transport to the API at `baseUrl`.
  Transport({
    required String baseUrl,
    Session? session,
    http.Client? httpClient,
  }) : _baseUrl = baseUrl.endsWith('/')
           ? baseUrl.substring(0, baseUrl.length - 1)
           : baseUrl,
       _session = session,
       _http = httpClient ?? http.Client(),
       _ownsHttp = httpClient == null;

  final String _baseUrl;
  final Session? _session;
  final http.Client _http;
  final bool _ownsHttp;

  /// `path` on the API's origin.
  Uri url(String path) => Uri.parse('$_baseUrl$path');

  /// `call`'s full URL, its query included, sent nowhere: a Browser
  /// route's, for a browser to follow.
  Uri urlOf(Call call) => _url(call);

  /// Sends `call`; its success's JSON body, read by `decode`.
  Future<T> json<T>(
    Call call,
    T Function(Object? json) decode,
    RequestOptions? options,
  ) async {
    final response = await _send(call, options, 'application/json');
    try {
      final text = utf8.decode(response.bodyBytes);
      return decode(text.isEmpty ? null : jsonDecode(text));
    } on Object catch (error) {
      throw ApiException(
        response.statusCode,
        'invalid_response',
        'The API answered with a body the client cannot read: $error',
      );
    }
  }

  /// Sends `call`, whose success has no body.
  Future<void> none(Call call, RequestOptions? options) async {
    await _send(call, options, '*/*');
  }

  /// Sends `call`; its success's raw body.
  Future<Bytes> bytes(Call call, RequestOptions? options) async {
    final response = await _send(call, options, '*/*');
    return Bytes(
      response.bodyBytes,
      contentType:
          response.headers['content-type'] ?? 'application/octet-stream',
    );
  }

  /// Closes the HTTP client, unless it was handed in.
  void close() {
    if (_ownsHttp) _http.close();
  }

  Uri _url(Call call) {
    final query = <String, String>{
      for (final MapEntry(:key, :value) in call.query.entries)
        if (value != null && '$value'.isNotEmpty) key: '$value',
    };
    final url = this.url(call.path);
    return query.isEmpty ? url : url.replace(queryParameters: query);
  }

  Future<http.Response> _send(
    Call call,
    RequestOptions? options,
    String accept,
  ) async {
    options ??= const RequestOptions();
    final token = call.secured ? await _session?.token() : null;
    final request = http.Request(call.method, _url(call));
    final headers = <String, String>{'Accept': accept};
    if (token != null && token.isNotEmpty) {
      headers['Authorization'] = 'Bearer $token';
    }
    if (call.bytes case final bytes?) {
      request.bodyBytes = bytes.data;
      headers['Content-Type'] = bytes.contentType;
    } else if (call.json case final json?) {
      request.body = jsonEncode(json);
      headers['Content-Type'] = 'application/json';
    }
    for (final MapEntry(:key, :value) in call.headers.entries) {
      if (value != null) headers[key] = _headerValue(key, '$value');
    }
    request.headers
      ..addAll(headers)
      ..addAll(options.headers);
    // A failure carries the key it sent, for a retry to send again.
    final sentKey = [
      for (final MapEntry(:key, :value) in request.headers.entries)
        if (key.toLowerCase() == 'idempotency-key') value,
    ].firstOrNull;
    final http.Response response;
    try {
      var answer = _http.send(request).then(http.Response.fromStream);
      if (options.timeout case final timeout?) {
        answer = answer.timeout(timeout);
      }
      response = await answer;
    } on TimeoutException {
      throw ApiException(
        0,
        'timeout',
        'The server did not answer in time',
        idempotencyKey: sentKey,
      );
    } on Exception {
      throw ApiException(
        0,
        'network_error',
        'Cannot reach the server',
        idempotencyKey: sentKey,
      );
    }
    final status = response.statusCode;
    if (status >= 200 && status < 300) return response;
    final error = _error(response, sentKey);
    // Only a 401 for the token this call sent says the session is over; a
    // call sent without one says nothing about it.
    if (status == 401 &&
        token != null &&
        token.isNotEmpty &&
        !options.keepSession) {
      await _session?.expired(token);
    }
    throw error;
  }

  static ApiException _error(http.Response response, String? idempotencyKey) {
    Object? payload;
    try {
      payload = jsonDecode(utf8.decode(response.bodyBytes));
    } on Object {
      // An empty or non-JSON body.
    }
    final error = switch (payload) {
      {'error': final Map<String, Object?> error} => error,
      _ => const <String, Object?>{},
    };
    final status = response.statusCode;
    return ApiException(
      status,
      switch (error['code']) {
        final String code => code,
        _ => 'unknown',
      },
      switch (error['message']) {
        final String message => message,
        _ =>
          _fallbackMessages[status] ??
              (response.reasonPhrase ?? 'Request failed'),
      },
      details: _details(error['details']),
      idempotencyKey: idempotencyKey,
    );
  }

  static Map<String, List<FieldIssue>> _details(Object? details) {
    if (details is! Map<String, Object?>) return const {};
    return {
      for (final MapEntry(:key, :value) in details.entries)
        if (value is List<Object?>)
          key: [
            for (final issue in value)
              if (issue is Map<String, Object?>)
                FieldIssue(
                  code: switch (issue['code']) {
                    final String code => code,
                    _ => 'invalid',
                  },
                  message: switch (issue['message']) {
                    final String message => message,
                    _ => 'Invalid value',
                  },
                  params: switch (issue['params']) {
                    final Map<String, Object?> params => params,
                    _ => const {},
                  },
                ),
          ],
    };
  }
}

/// A list read a page at a time, for an infinite list: [load] reads the
/// first page, [more] the next one, and [stream] gives every row read so
/// far each time a page arrives (or the error a page failed with).
///
/// ```dart
/// final pager = api.users.listPager(q: 'ada');
/// await pager.load();
/// // at the end of the list on screen:
/// await pager.more();
/// ```
final class Pager<T> {
  Pager._(this._read);

  /// A pager over a list paged by number: `read(page)` reads page `page`,
  /// from 1, and says whether rows remain after it.
  factory Pager.numbered(Future<(List<T>, bool)> Function(int page) read) =>
      Pager._((start) async {
        final page = start is int ? start : 1;
        final (rows, remain) = await read(page);
        return (rows, remain ? page + 1 : null);
      });

  /// A pager over a list paged by cursor: `read(cursor)` reads the page at
  /// `cursor` (the first at `null`) and gives the next page's cursor,
  /// `null` on the last page.
  factory Pager.cursor(
    Future<(List<T>, String?)> Function(String? cursor) read,
  ) => Pager._((start) => read(start is String ? start : null));

  final Future<(List<T>, Object?)> Function(Object? start) _read;
  final StreamController<List<T>> _changes =
      StreamController<List<T>>.broadcast();
  List<T> _items = List.unmodifiable(<T>[]);
  Object? _next;
  bool _last = false;
  int _generation = 0;
  Future<List<T>>? _reading;

  /// Every row read so far, in the list's order.
  List<T> get items => _items;

  /// Whether [more] has a page left to read: false once the last page is
  /// read.
  bool get hasMore => !_last;

  /// Whether a page is being read.
  bool get isLoading => _reading != null;

  /// [items], each time a page arrives.
  Stream<List<T>> get stream => _changes.stream;

  /// Reads the first page, dropping every row read before (a refresh).
  Future<List<T>> load() {
    _generation++;
    _items = List.unmodifiable(<T>[]);
    _next = null;
    _last = false;
    return _reading = _page();
  }

  /// Reads the next page and appends its rows: the first page when none
  /// is read yet, nothing after the last page. While a page is being
  /// read, it waits for that one.
  Future<List<T>> more() {
    if (!hasMore) return Future.value(_items);
    return _reading ??= _page();
  }

  /// Closes [stream].
  Future<void> close() => _changes.close();

  Future<List<T>> _page() async {
    final generation = _generation;
    try {
      final (rows, next) = await _read(_next);
      if (generation != _generation) return _items;
      _items = List.unmodifiable([..._items, ...rows]);
      _next = next;
      _last = next == null;
      if (!_changes.isClosed) _changes.add(_items);
      return _items;
    } catch (error, stackTrace) {
      if (generation == _generation && !_changes.isClosed) {
        _changes.addError(error, stackTrace);
      }
      rethrow;
    } finally {
      if (generation == _generation) _reading = null;
    }
  }
}

/// Whether the App is in the foreground, which every [poll] follows. It
/// starts `true`; a Flutter App sets it from its lifecycle once, at
/// start-up:
///
/// ```dart
/// AppLifecycleListener(
///   onStateChange: (state) =>
///       AppLifecycle.foreground = state == AppLifecycleState.resumed,
/// );
/// ```
abstract final class AppLifecycle {
  static bool _foreground = true;
  static final _changes = StreamController<bool>.broadcast(sync: true);

  /// Whether the App is in the foreground.
  static bool get foreground => _foreground;

  /// The App came to the foreground (`true`) or left it (`false`).
  static set foreground(bool value) {
    if (value == _foreground) return;
    _foreground = value;
    _changes.add(value);
  }

  /// Each change of [foreground].
  static Stream<bool> get changes => _changes.stream;
}

/// `call`'s answers: one at once, then one every `every` (counted from
/// the previous answer, so calls never overlap), until `until` holds for
/// an answer, which is the stream's last. A failed call is an error event
/// and polling goes on. While the App is in the background
/// ([AppLifecycle.foreground] is `false`) or the subscription is paused,
/// no call is made; on return, one is made at once. Cancelling the
/// subscription stops it.
///
/// ```dart
/// poll(() => api.bills.get(id), every: const Duration(seconds: 3),
///     until: (bill) => bill.paid);
/// ```
Stream<T> poll<T>(
  Future<T> Function() call, {
  required Duration every,
  bool Function(T value)? until,
}) {
  late final StreamController<T> controller;
  StreamSubscription<bool>? lifecycle;
  Timer? timer;
  var calling = false;
  var done = false;

  bool running() => !done && !controller.isPaused && AppLifecycle.foreground;

  void halt() {
    timer?.cancel();
    timer = null;
  }

  void stop() {
    done = true;
    halt();
    unawaited(lifecycle?.cancel());
  }

  Future<void> tick() async {
    timer = null;
    if (calling || !running()) return;
    calling = true;
    try {
      final value = await call();
      if (done) return;
      controller.add(value);
      if (until?.call(value) ?? false) {
        done = true;
        unawaited(controller.close());
        return;
      }
    } on Object catch (error, stack) {
      if (done) return;
      controller.addError(error, stack);
    } finally {
      calling = false;
    }
    if (running()) timer = Timer(every, tick);
  }

  void resume() {
    if (timer == null && !calling) unawaited(tick());
  }

  controller = StreamController<T>(
    onListen: () {
      lifecycle = AppLifecycle.changes.listen(
        (foreground) => foreground ? resume() : halt(),
      );
      unawaited(tick());
    },
    onPause: halt,
    onResume: resume,
    onCancel: stop,
  );
  return controller.stream;
}

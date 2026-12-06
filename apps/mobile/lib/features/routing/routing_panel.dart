import 'dart:async';

import 'package:easy_localization/easy_localization.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../data/models/plan.dart';
import '../../providers/providers.dart';
import '../../features/home/widgets/bledi_map.dart';

/// Bottom sheet showing the itinerary summary and step-by-step instructions.
class RoutingPanel extends ConsumerWidget {
  const RoutingPanel({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final result = ref.watch(routingProvider);
    final theme = Theme.of(context);

    if (result.hasError) {
      return _ErrorBody(
        message: _errorText(context, result.errorMessage),
        canRetry: result.canRetry,
        retryAfterSeconds: result.retryAfterSeconds,
        onRetry: () =>
            ref.read(routingProvider.notifier).routeCurrentSelection(),
      );
    }

    final itinerary = result.itinerary;
    if (itinerary == null) {
      final label = result.showProgress
          ? 'routing_progress'.tr()
          : result.status == RoutingStatus.empty
          ? 'no_route'.tr()
          : 'routing'.tr();
      return SizedBox(height: 220, child: Center(child: Text(label)));
    }

    final steps = itinerary.displaySteps;

    return DraggableScrollableSheet(
      expand: false,
      initialChildSize: 0.55,
      minChildSize: 0.3,
      maxChildSize: 0.92,
      builder: (context, scrollController) => ListView(
        controller: scrollController,
        padding: const EdgeInsets.fromLTRB(16, 0, 16, 24),
        children: [
          _SummaryCard(itinerary: itinerary, stepCount: steps.length),
          // A visible notice when the backend could not provide geometry for
          // every leg. The map draws only real geometry, so the missing parts
          // appear as breaks -- this explains them rather than hiding them.
          if (!itinerary.geometryComplete) ...[
            const SizedBox(height: 12),
            _GeometryNotice(),
          ],
          Text(
            'steps'.tr(),
            style: theme.textTheme.titleMedium?.copyWith(
              fontWeight: FontWeight.bold,
            ),
          ),
          const SizedBox(height: 8),
          for (var i = 0; i < steps.length; i++)
            _StepTile(step: steps[i], index: i, all: steps),
        ],
      ),
    );
  }

  /// State only stores localization keys; no raw backend/exception text.
  static String _errorText(BuildContext context, String? key) {
    if (key == null || key.isEmpty) return 'route_error_generic'.tr();
    return key.tr();
  }
}

/// Duration / transfers / fare / wait / estimated summary.
class _SummaryCard extends StatelessWidget {
  const _SummaryCard({required this.itinerary, required this.stepCount});

  final PlanItinerary itinerary;
  final int stepCount;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final wait = itinerary.firstBoardingWaitMin;

    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Icon(Icons.schedule, color: theme.colorScheme.primary),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    '${'total_duration'.tr()}: ${formatDuration(context, itinerary.durationMin)}',
                    style: theme.textTheme.titleMedium?.copyWith(
                      fontWeight: FontWeight.bold,
                    ),
                  ),
                ),
              ],
            ),
            const SizedBox(height: 10),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                _Chip(
                  icon: Icons.swap_horiz,
                  label: '${'transfers'.tr()}: ${itinerary.transfers}',
                ),
                if (itinerary.hasFare)
                  _Chip(
                    icon: Icons.payments_outlined,
                    label:
                        '${'fare'.tr()}: ${itinerary.fareDinars!.toStringAsFixed(2)} DT',
                  ),
                _Chip(
                  icon: Icons.list_alt,
                  label: '${'steps'.tr()}: $stepCount',
                ),
                if (itinerary.estimated)
                  _Chip(icon: Icons.history, label: 'estimated'.tr()),
                // The first boarding wait only. Hidden entirely when the API
                // does not provide one -- never fabricated.
                if (wait != null)
                  _Chip(
                    icon: Icons.access_time,
                    label:
                        '${'boarding_wait'.tr()}: ${formatDuration(context, wait)}',
                  ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

/// Visible explanation that the route geometry is incomplete for some legs.
class _GeometryNotice extends StatelessWidget {
  const _GeometryNotice();

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: theme.colorScheme.tertiaryContainer,
        borderRadius: BorderRadius.circular(12),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(
            Icons.warning_amber_rounded,
            color: theme.colorScheme.onTertiaryContainer,
          ),
          const SizedBox(width: 10),
          Expanded(
            child: Text(
              'geometry_incomplete'.tr(),
              style: theme.textTheme.bodySmall?.copyWith(
                color: theme.colorScheme.onTertiaryContainer,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _Chip extends StatelessWidget {
  const _Chip({required this.icon, required this.label});

  final IconData icon;
  final String label;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
      decoration: BoxDecoration(
        color: theme.colorScheme.surfaceContainerHighest,
        borderRadius: BorderRadius.circular(20),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(icon, size: 14, color: theme.colorScheme.onSurfaceVariant),
          const SizedBox(width: 6),
          Text(label, style: theme.textTheme.labelMedium),
        ],
      ),
    );
  }
}

/// One instruction row: mode icon, line/target, distance and backend duration.
class _StepTile extends StatelessWidget {
  const _StepTile({required this.step, required this.index, required this.all});

  final PlanLegDisplay step;
  final int index;
  final List<PlanLegDisplay> all;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final leg = step.leg;
    final color = planStepColor(leg);
    final title = step.isRide
        ? (step.line ?? planStepLabel(context, step))
        : planStepLabel(context, step);
    final target = step.targetFor(all, index) ?? step.toName ?? step.label;

    // Backend per-leg duration (merged for a grouped ride). Shown plainly --
    // no "~" and no straight-line estimate. Unknown values stay a dash rather
    // than a fabricated number.
    final duration = step.durationMin != null
        ? formatDuration(context, step.durationMin!)
        : '—';

    final details = <String>[
      if (step.distanceMeters != null && step.distanceMeters! > 5)
        formatDistance(step.distanceMeters!),
      duration,
      if (step.stops > 1) '${step.stops} ${'stops'.tr()}',
    ];

    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 6),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Column(
            children: [
              Container(
                width: 32,
                height: 32,
                decoration: BoxDecoration(
                  color: color.withValues(alpha: 0.15),
                  shape: BoxShape.circle,
                  border: Border.all(color: color),
                ),
                child: Icon(planStepIcon(step), size: 16, color: color),
              ),
              if (index < all.length - 1)
                Container(
                  width: 2,
                  height: 22,
                  color: color.withValues(alpha: 0.4),
                ),
            ],
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Padding(
              padding: const EdgeInsets.only(top: 4),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    title,
                    style: theme.textTheme.bodyLarge?.copyWith(
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                  if (target != null && target.isNotEmpty)
                    Text(
                      target,
                      style: theme.textTheme.bodySmall?.copyWith(
                        color: theme.colorScheme.onSurfaceVariant,
                      ),
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                    ),
                  if (details.isNotEmpty)
                    Text(
                      details.join(' · '),
                      style: theme.textTheme.labelSmall?.copyWith(
                        color: theme.colorScheme.onSurfaceVariant,
                      ),
                    ),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _ErrorBody extends StatelessWidget {
  const _ErrorBody({
    required this.message,
    required this.canRetry,
    required this.onRetry,
    this.retryAfterSeconds = 0,
  });

  final String message;
  final bool canRetry;
  final VoidCallback onRetry;
  final int retryAfterSeconds;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(24, 8, 24, 40),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(
            Icons.error_outline,
            size: 36,
            color: Theme.of(context).colorScheme.error,
          ),
          const SizedBox(height: 12),
          Text(message, textAlign: TextAlign.center),
          const SizedBox(height: 16),
          if (canRetry)
            _RetryButton(seconds: retryAfterSeconds, onPressed: onRetry),
          if (canRetry) const SizedBox(height: 8),
          FilledButton.tonal(
            onPressed: () => Navigator.of(context).pop(),
            child: Text('close'.tr()),
          ),
        ],
      ),
    );
  }
}

/// Retry control that honours a Retry-After delay (already capped by the
/// notifier client side). The button is disabled until the delay elapses.
class _RetryButton extends StatefulWidget {
  const _RetryButton({required this.seconds, required this.onPressed});

  final int seconds;
  final VoidCallback onPressed;

  @override
  State<_RetryButton> createState() => _RetryButtonState();
}

class _RetryButtonState extends State<_RetryButton> {
  late int _remaining;
  Timer? _timer;

  @override
  void initState() {
    super.initState();
    _remaining = widget.seconds;
    _startTimer();
  }

  void _startTimer() {
    if (_remaining <= 0) return;
    _timer = Timer.periodic(const Duration(seconds: 1), (timer) {
      if (!mounted) return;
      setState(() => _remaining--);
      if (_remaining <= 0) timer.cancel();
    });
  }

  @override
  void didUpdateWidget(covariant _RetryButton oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.seconds != oldWidget.seconds) {
      _timer?.cancel();
      _remaining = widget.seconds;
      _startTimer();
    }
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return FilledButton.tonal(
      onPressed: _remaining > 0 ? null : widget.onPressed,
      child: Text('retry'.tr()),
    );
  }
}

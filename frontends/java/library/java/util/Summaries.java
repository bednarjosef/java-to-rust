package library.java.util;

/** The summaries of the numbers of a stream. */
public final class Summaries {
    private Summaries() {}

    public static IntSummaryStatistics summaryOf(int[] values) {
        IntSummaryStatistics all = new IntSummaryStatistics();
        for (int value : values) {
            all.accept(value);
        }
        return all;
    }

    public static LongSummaryStatistics summaryOf(long[] values) {
        LongSummaryStatistics all = new LongSummaryStatistics();
        for (long value : values) {
            all.accept(value);
        }
        return all;
    }

    public static DoubleSummaryStatistics summaryOf(double[] values) {
        DoubleSummaryStatistics all = new DoubleSummaryStatistics();
        for (double value : values) {
            all.accept(value);
        }
        return all;
    }

    public static <T> IntSummaryStatistics intSummary(java.util.List<T> of, java.util.function.ToIntFunction<T> value) {
        IntSummaryStatistics all = new IntSummaryStatistics();
        for (T t : of) {
            all.accept(value.applyAsInt(t));
        }
        return all;
    }

    public static <T> LongSummaryStatistics longSummary(java.util.List<T> of, java.util.function.ToLongFunction<T> value) {
        LongSummaryStatistics all = new LongSummaryStatistics();
        for (T t : of) {
            all.accept(value.applyAsLong(t));
        }
        return all;
    }

    public static <T> DoubleSummaryStatistics doubleSummary(java.util.List<T> of, java.util.function.ToDoubleFunction<T> value) {
        DoubleSummaryStatistics all = new DoubleSummaryStatistics();
        for (T t : of) {
            all.accept(value.applyAsDouble(t));
        }
        return all;
    }
}

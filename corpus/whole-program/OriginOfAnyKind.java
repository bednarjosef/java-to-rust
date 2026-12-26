import java.util.List;

/** A field of any kind of a class, where there are objects of one kind, and a method that is told
 * more than it needs. */
public class OriginOfAnyKind {
    abstract static class Supplier<T, B extends Supplier<T, B>> {
        @SuppressWarnings("unchecked")
        B self() {
            return (B) this;
        }

        abstract T get();
    }

    abstract static class Origin<T, B extends Origin<T, B>> extends Supplier<T, B> {
        final T origin;

        Origin(T origin) {
            this.origin = origin;
        }

        @Override
        T get() {
            return origin;
        }

        abstract int length();
    }

    static final class Words extends Origin<List<String>, Words> {
        Words(List<String> words) {
            super(words);
        }

        @Override
        int length() {
            return get().size();
        }
    }

    static class Builder {
        private Origin<?, ?> origin;
        private int extra;

        private static <T, B extends Origin<T, B>> Origin<T, B> checked(Origin<T, B> origin) {
            return origin;
        }

        Builder setWords(List<String> words) {
            this.origin = checked(new Words(words));
            return this;
        }

        Builder setExtra(int extra) {
            this.extra = extra;
            return this;
        }

        Origin<?, ?> checkOrigin() {
            if (origin == null) {
                throw new IllegalStateException("no origin");
            }
            return origin;
        }

        int get() {
            return checkOrigin().length() + extra;
        }
    }

    public static void main(String[] args) {
        System.out.println(new Builder().setWords(List.of("a", "b")).setExtra(3).get());
        System.out.println(new Builder().setExtra(1).setWords(List.of("c")).get());
        try {
            System.out.println(new Builder().setExtra(1).get());
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage());
        }
    }
}

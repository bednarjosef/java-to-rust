import java.io.IOException;

/** An object around a text that things are appended to, which is made for any kind of such a text. */
public class AroundBuilders {
    static final class AppendException extends RuntimeException {
        AppendException(Throwable cause) {
            super(cause);
        }
    }

    static abstract class Quiet {
        abstract Quiet append(CharSequence text);

        abstract Quiet append(char c);

        static Quiet around(Appendable a) {
            if (a instanceof StringBuilder) {
                return new Built((StringBuilder) a);
            }
            return new Other(a);
        }
    }

    private static final class Built extends Quiet {
        private final StringBuilder text;

        Built(StringBuilder text) {
            this.text = text;
        }

        @Override
        Built append(CharSequence more) {
            text.append(more);
            return this;
        }

        @Override
        Quiet append(char c) {
            text.append(c);
            return this;
        }

        @Override
        public String toString() {
            return text.toString();
        }
    }

    private static final class Other extends Quiet {
        private final Appendable to;

        Other(Appendable to) {
            this.to = to;
        }

        @Override
        Quiet append(CharSequence more) {
            try {
                to.append(more);
            } catch (IOException e) {
                throw new AppendException(e);
            }
            return this;
        }

        @Override
        Quiet append(char c) {
            try {
                to.append(c);
            } catch (IOException e) {
                throw new AppendException(e);
            }
            return this;
        }
    }

    record Tree(String name, Tree... parts) {
        String text() {
            StringBuilder out = new StringBuilder();
            write(Quiet.around(out), 0);
            return out.toString();
        }

        void write(Quiet out, int depth) {
            for (int i = 0; i < depth; i++) {
                out.append(' ').append("- ");
            }
            out.append(name).append('\n');
            for (Tree part : parts) {
                part.write(out, depth + 1);
            }
        }
    }

    static <T extends Appendable> T list(T out, Tree tree) {
        Quiet quiet = Quiet.around(out);
        for (Tree part : tree.parts()) {
            quiet.append(part.name()).append(',');
        }
        return out;
    }

    public static void main(String[] args) {
        Tree tree = new Tree("all", new Tree("a", new Tree("a1"), new Tree("a2")), new Tree("b"));
        System.out.print(tree.text());
        StringBuilder names = new StringBuilder("parts: ");
        System.out.println(list(names, tree).append(" of ").append(tree.name()));
    }
}

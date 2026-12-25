import java.util.ArrayList;
import java.util.List;

/** A builder whose setters check what they get and ask each other, begun in several ways. */
public class StylesOfPens {
    static final class Style {
        static final Style PLAIN = Builder.create().get();
        static final Style FINE = PLAIN.builder().setWidth(1).setTip('v').get();

        private final int width;
        private final String tip;
        private final String mark;
        private final List<String> notes;

        private Style(Builder b) {
            this.width = b.width;
            this.tip = b.tip;
            this.mark = b.mark;
            this.notes = new ArrayList<>(b.notes);
            check();
        }

        private void check() {
            if (tip.equals(mark)) {
                throw new IllegalArgumentException("the mark is the tip: " + mark);
            }
        }

        Builder builder() {
            return new Builder(this);
        }

        @Override
        public String toString() {
            return width + tip + (mark == null ? "" : "/" + mark) + notes;
        }
    }

    static final class Builder {
        private int width;
        private String tip = "o";
        private String mark;
        private final List<String> notes = new ArrayList<>();

        static Builder create() {
            return new Builder().setWidth(3).setTip("-").setNote("made");
        }

        Builder() {
        }

        Builder(Style s) {
            width = s.width;
            tip = s.tip;
            mark = s.mark;
            notes.addAll(s.notes);
        }

        Builder setWidth(int width) {
            if (width < 0) {
                throw new IllegalArgumentException("width " + width);
            }
            this.width = width;
            return this;
        }

        Builder setTip(char tip) {
            return setTip(String.valueOf(tip));
        }

        Builder setTip(String tip) {
            if (tip.isEmpty()) {
                throw new IllegalArgumentException("no tip");
            }
            this.tip = tip;
            return this;
        }

        Builder setMark(String mark) {
            this.mark = mark;
            return setNote("marked " + mark);
        }

        Builder setNote(String note) {
            notes.add(note);
            return this;
        }

        Style get() {
            return new Style(this);
        }
    }

    public static void main(String[] args) {
        System.out.println(Style.PLAIN + " " + Style.FINE);
        Style bold = Style.PLAIN.builder().setWidth(9).setMark("b").get();
        System.out.println(bold + " " + bold.builder().setNote("again").get());
        Builder kept = Style.FINE.builder().setMark("k");
        kept.setWidth(2).setNote("kept");
        System.out.println(kept.get());
        for (int width = 1; width > -2; width -= 2) {
            try {
                System.out.println(bold.builder().setWidth(width).setTip('b').get());
            } catch (IllegalArgumentException e) {
                System.out.println(e.getMessage());
            }
        }
        Builder last = Builder.create();
        for (String note : new String[] {"x", "y"}) {
            last = last.setNote(note);
        }
        System.out.println(last.get());
    }
}

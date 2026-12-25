import java.util.*;

/** Kinds of blocks that lay out one another, one made just to be asked for its lines. */
public class TextLayout {
    enum Align { LEFT, RIGHT, CENTER, JUSTIFY }

    interface Block {
        List<String> layout(int width);
    }

    record Paragraph(String text, Align align) implements Block {
        public List<String> layout(int width) {
            List<String> lines = new ArrayList<>();
            List<String> line = new ArrayList<>();
            int length = 0;
            for (String word : text.split("\\s+")) {
                if (!line.isEmpty() && length + 1 + word.length() > width) {
                    lines.add(shape(line, length, width, false));
                    line.clear();
                    length = 0;
                }
                length += (line.isEmpty() ? 0 : 1) + word.length();
                line.add(word);
            }
            if (!line.isEmpty()) lines.add(shape(line, length, width, true));
            return lines;
        }

        private String shape(List<String> words, int length, int width, boolean last) {
            String plain = String.join(" ", words);
            int free = width - length;
            return switch (align) {
                case LEFT -> plain;
                case RIGHT -> " ".repeat(free) + plain;
                case CENTER -> " ".repeat(free / 2) + plain;
                case JUSTIFY -> {
                    if (last || words.size() == 1) yield plain;
                    int gaps = words.size() - 1;
                    StringBuilder out = new StringBuilder(words.get(0));
                    for (int i = 1; i < words.size(); i++) {
                        int extra = free / gaps + (i <= free % gaps ? 1 : 0);
                        out.append(" ".repeat(1 + extra)).append(words.get(i));
                    }
                    yield out.toString();
                }
            };
        }
    }

    record Items(List<String> items, boolean numbered) implements Block {
        public List<String> layout(int width) {
            List<String> lines = new ArrayList<>();
            int number = 1;
            for (String item : items) {
                String mark = numbered ? number++ + ". " : "* ";
                boolean first = true;
                for (String line : new Paragraph(item, Align.LEFT).layout(width - mark.length())) {
                    lines.add((first ? mark : " ".repeat(mark.length())) + line);
                    first = false;
                }
            }
            return lines;
        }
    }

    record Rule(char mark) implements Block {
        public List<String> layout(int width) {
            return List.of(String.valueOf(mark).repeat(width));
        }
    }

    record Boxed(Block inner) implements Block {
        public List<String> layout(int width) {
            List<String> lines = new ArrayList<>();
            String edge = "+" + "-".repeat(width - 2) + "+";
            lines.add(edge);
            for (String line : inner.layout(width - 4)) {
                lines.add("| " + line + " ".repeat(width - 4 - line.length()) + " |");
            }
            lines.add(edge);
            return lines;
        }
    }

    public static void main(String[] args) {
        String text = "The quick brown fox jumps over the lazy dog and then sits down beside it, "
                + "because both of them have seen enough running for one day.";
        List<Block> blocks = new ArrayList<>();
        for (Align align : Align.values()) blocks.add(new Paragraph(text, align));
        blocks.add(new Rule('='));
        blocks.add(new Items(List.of("wash the dishes", "write a letter to the neighbours about the hedge", "sleep"), true));
        blocks.add(new Items(List.of("one", "two"), false));
        blocks.add(new Boxed(new Boxed(new Paragraph("a box within a box holds little text", Align.CENTER))));
        int count = 0;
        for (Block block : blocks) {
            for (String line : block.layout(34)) {
                System.out.println(line);
                count++;
            }
            System.out.println();
        }
        System.out.println(count + " lines");
    }
}

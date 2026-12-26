import java.util.EnumMap;
import java.util.Map;

public class PiecesOfSides {
    enum Side {
        LEFT, RIGHT;

        Side other() {
            return this == LEFT ? RIGHT : LEFT;
        }
    }

    enum Piece {
        TOWER(Side.LEFT, "T"), KNIGHT(Side.LEFT, "K"), TOWER_BACK(Side.RIGHT, "t"), KNIGHT_BACK(Side.RIGHT, "k");

        static final Map<Side, StringBuilder> LETTERS = new EnumMap<>(Side.class);

        static {
            for (Piece p : values()) {
                LETTERS.computeIfAbsent(p.side, s -> new StringBuilder()).append(p.letter);
            }
        }

        final Side side;
        final String letter;

        Piece(Side side, String letter) {
            this.side = side;
            this.letter = letter;
        }
    }

    public static void main(String[] args) {
        Map<Side, Integer> won = new EnumMap<>(Side.class);
        won.put(Side.LEFT, 0);
        won.put(Side.RIGHT, 0);
        String moves = "TkKtTTk";
        for (char c : moves.toCharArray()) {
            for (Piece p : Piece.values()) {
                if (p.letter.charAt(0) == c) {
                    won.merge(p.side, 1 + p.ordinal(), Integer::sum);
                }
            }
        }
        for (Side side : Side.values()) {
            System.out.println(side + " " + Piece.LETTERS.get(side) + " " + won.get(side) + " " + (won.get(side) > won.get(side.other())));
        }
    }
}

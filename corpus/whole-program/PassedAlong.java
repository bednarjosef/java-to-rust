import java.util.ArrayList;
import java.util.List;
import java.util.Random;

/** Parameters whose value another argument has too, and some that only look as if they did. */
public class PassedAlong {
    static class Game {
        final Random random;
        final int width;
        int turn = 1;
        final List<Piece> pieces = new ArrayList<>();
        final String title;

        Game(long seed, int width, String title) {
            this.random = new Random(seed);
            this.width = width;
            this.title = title;
            pieces.add(new Walker(this, width));
            pieces.add(new Jumper(this, width));
        }

        void play() {
            for (Piece piece : pieces) {
                piece.move(this, random, turn);
            }
            turn++;
            describe(title, 2);
        }

        /** Calls itself with what it was given. */
        void describe(String name, int depth) {
            if (depth > 0) {
                describe(name, depth - 1);
            } else {
                System.out.println(name + " after turn " + turn);
            }
        }
    }

    abstract static class Piece {
        int at;

        Piece(int start) {
            at = start;
        }

        abstract void move(Game game, Random random, int turn);
    }

    static class Walker extends Piece {
        Walker(Game game, int width) {
            super(width / 2);
        }

        @Override
        void move(Game game, Random random, int turn) {
            game.turn += 10;
            // The turn is the one of the call, not the one that the game is at now.
            at = (at + random.nextInt(3) + turn) % game.width;
            game.turn -= 10;
        }
    }

    static class Jumper extends Piece {
        Jumper(Game game, int width) {
            super(game.width - width + 1);
        }

        @Override
        void move(Game game, Random random, int turn) {
            at = random.nextInt(game.width);
        }
    }

    record Box(int side, Box inner) {
        /** The inner box can be missing. */
        static int depth(Box box, Box inner) {
            return inner == null ? 1 : 1 + depth(inner, inner.inner);
        }

        /** Two calls, and only one of them gives the box's own side. */
        static int area(Box box, int side) {
            return side * box.side;
        }
    }

    public static void main(String[] args) {
        Game game = new Game(5, 20, "Game");
        for (int i = 0; i < 3; i++) {
            game.play();
            System.out.println(game.pieces.get(0).at + " " + game.pieces.get(1).at);
        }
        Box small = new Box(2, null);
        Box large = new Box(5, new Box(4, small));
        System.out.println(Box.depth(large, large.inner) + " " + Box.area(large, large.side) + " " + Box.area(large, 1));
    }
}

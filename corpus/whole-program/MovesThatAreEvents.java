import java.util.*;

/** Moves that a board tells others about, though nobody listens, and that are compared by what they are. */
public class MovesThatAreEvents {
    interface Event {
        String type();
    }

    interface Listener {
        void onEvent(Event event);
    }

    static class Move implements Event {
        final int from;
        final int to;
        int score;

        Move(int from, int to) {
            this.from = from;
            this.to = to;
        }

        @Override
        public String type() {
            return "move";
        }

        @Override
        public boolean equals(Object obj) {
            if (obj == null || !(obj instanceof Move)) return false;
            Move move = (Move) obj;
            return move.from == from && move.to == to;
        }

        @Override
        public int hashCode() {
            return Objects.hash(from, to);
        }
    }

    static class Backup implements Event {
        final int castled;
        final Move move;

        Backup(Board board, Move move) {
            this.castled = board.castled;
            this.move = move;
        }

        @Override
        public String type() {
            return "back";
        }
    }

    static class Setting {
        private Move king;
        private Move queen;

        Setting(boolean plain) {
            if (plain) {
                king = new Move(4, 6);
                queen = new Move(4, 2);
            }
        }

        Move king() {
            return king;
        }

        Move queen() {
            return queen;
        }

        boolean castles(Move move) {
            return move.equals(king()) || move.equals(queen());
        }
    }

    static class Board implements Event {
        private final Map<String, List<Listener>> listeners = new TreeMap<>();
        private final Setting setting = new Setting(true);
        Move best;
        private final Deque<Backup> backups = new ArrayDeque<>();
        final Deque<Move> done = new ArrayDeque<>();
        int castled;

        Board() {
            listeners.put("move", new ArrayList<>());
            listeners.put("back", new ArrayList<>());
            listeners.put("board", new ArrayList<>());
        }

        void play(Move move) {
            backups.addLast(new Backup(this, move));
            if (setting.castles(move)) castled++;
            done.addLast(move);
            move.score += done.size() * 3 % 5;
            if (best == null || move.score > best.score) best = move;
            for (Listener l : listeners.get("move")) l.onEvent(move);
            if (done.size() == 4) for (Listener l : listeners.get("board")) l.onEvent(this);
        }

        @Override
        public String type() {
            return "board";
        }

        @Override
        public boolean equals(Object obj) {
            if (!(obj instanceof Board)) return false;
            Board board = (Board) obj;
            return board.castled == castled && board.done.size() == done.size();
        }

        @Override
        public int hashCode() {
            return castled;
        }

        void undo() {
            Backup last = backups.removeLast();
            castled = last.castled;
            done.removeLast();
            for (Listener l : listeners.get("back")) l.onEvent(last);
        }

        Move last() {
            return done.peekLast();
        }
    }

    public static void main(String[] args) {
        Board board = new Board();
        List<Move> all = new ArrayList<>(List.of(new Move(1, 2), new Move(4, 6), new Move(3, 2), new Move(4, 2)));
        for (Move m : all) {
            board.play(m);
            System.out.println(board.last().from + " " + board.last().to + " " + board.castled);
        }
        board.best.score = 9;
        for (Move m : all) System.out.print(m.score + " ");
        System.out.println(board.best.to);
        System.out.println(board.equals(new Board()));
        board.undo();
        board.undo();
        System.out.println(board.last().to + " " + board.castled);
        Setting none = new Setting(false);
        System.out.println(none.castles(all.get(1)) + " " + board.last().equals(all.get(3)));
    }
}

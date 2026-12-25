import java.util.ArrayList;
import java.util.List;

/** Counts the positions that follow from a chess position, move by move, and plays a short game. */
public class ChessMoves {
    static final int DEFAULT_POSITIONS = 24;

    enum Color {
        WHITE, BLACK;

        Color opponent() {
            return this == WHITE ? BLACK : WHITE;
        }

        int forward() {
            return this == WHITE ? 1 : -1;
        }

        int homeRow() {
            return this == WHITE ? 1 : 6;
        }
    }

    record Square(int column, int row) {
        boolean isOnBoard() {
            return column >= 0 && column < 8 && row >= 0 && row < 8;
        }

        Square moved(int columns, int rows) {
            return new Square(column + columns, row + rows);
        }

        @Override
        public String toString() {
            return "" + (char) ('a' + column) + (row + 1);
        }
    }

    record Move(Square from, Square to, Piece captured) {
        @Override
        public String toString() {
            return from + (captured == null ? "-" : "x") + to;
        }
    }

    abstract static class Piece {
        protected final Color color;

        Piece(Color color) {
            this.color = color;
        }

        abstract int value();

        abstract char symbol();

        abstract void addMoves(Board board, Square from, List<Move> moves);

        /** Adds the move if the square is free or holds a piece to take, and tells if it was free. */
        protected boolean tryMove(Board board, Square from, Square to, List<Move> moves) {
            if (!to.isOnBoard()) {
                return false;
            }
            Piece there = board.pieceAt(to);
            if (there == null) {
                moves.add(new Move(from, to, null));
                return true;
            }
            if (there.color != color) {
                moves.add(new Move(from, to, there));
            }
            return false;
        }
    }

    static class Pawn extends Piece {
        Pawn(Color color) {
            super(color);
        }

        @Override
        int value() {
            return 1;
        }

        @Override
        char symbol() {
            return 'p';
        }

        @Override
        void addMoves(Board board, Square from, List<Move> moves) {
            Square ahead = from.moved(0, color.forward());
            if (ahead.isOnBoard() && board.pieceAt(ahead) == null) {
                moves.add(new Move(from, ahead, null));
                Square further = ahead.moved(0, color.forward());
                if (from.row() == color.homeRow() && board.pieceAt(further) == null) {
                    moves.add(new Move(from, further, null));
                }
            }
            for (int side = -1; side <= 1; side += 2) {
                Square target = from.moved(side, color.forward());
                if (target.isOnBoard()) {
                    Piece there = board.pieceAt(target);
                    if (there != null && there.color != color) {
                        moves.add(new Move(from, target, there));
                    }
                }
            }
        }
    }

    static class Knight extends Piece {
        private static final int[][] JUMPS = {{1, 2}, {2, 1}, {2, -1}, {1, -2}, {-1, -2}, {-2, -1}, {-2, 1}, {-1, 2}};

        Knight(Color color) {
            super(color);
        }

        @Override
        int value() {
            return 3;
        }

        @Override
        char symbol() {
            return 'n';
        }

        @Override
        void addMoves(Board board, Square from, List<Move> moves) {
            for (int[] jump : JUMPS) {
                tryMove(board, from, from.moved(jump[0], jump[1]), moves);
            }
        }
    }

    static class King extends Piece {
        King(Color color) {
            super(color);
        }

        @Override
        int value() {
            return 1000;
        }

        @Override
        char symbol() {
            return 'k';
        }

        @Override
        void addMoves(Board board, Square from, List<Move> moves) {
            for (int columns = -1; columns <= 1; columns++) {
                for (int rows = -1; rows <= 1; rows++) {
                    if (columns != 0 || rows != 0) {
                        tryMove(board, from, from.moved(columns, rows), moves);
                    }
                }
            }
        }
    }

    abstract static class SlidingPiece extends Piece {
        SlidingPiece(Color color) {
            super(color);
        }

        protected void slide(Board board, Square from, int columns, int rows, List<Move> moves) {
            Square to = from.moved(columns, rows);
            while (tryMove(board, from, to, moves)) {
                to = to.moved(columns, rows);
            }
        }
    }

    static class Rook extends SlidingPiece {
        Rook(Color color) {
            super(color);
        }

        @Override
        int value() {
            return 5;
        }

        @Override
        char symbol() {
            return 'r';
        }

        @Override
        void addMoves(Board board, Square from, List<Move> moves) {
            slide(board, from, 1, 0, moves);
            slide(board, from, -1, 0, moves);
            slide(board, from, 0, 1, moves);
            slide(board, from, 0, -1, moves);
        }
    }

    static class Bishop extends SlidingPiece {
        Bishop(Color color) {
            super(color);
        }

        @Override
        int value() {
            return 3;
        }

        @Override
        char symbol() {
            return 'b';
        }

        @Override
        void addMoves(Board board, Square from, List<Move> moves) {
            slide(board, from, 1, 1, moves);
            slide(board, from, -1, 1, moves);
            slide(board, from, 1, -1, moves);
            slide(board, from, -1, -1, moves);
        }
    }

    static class Queen extends SlidingPiece {
        Queen(Color color) {
            super(color);
        }

        @Override
        int value() {
            return 9;
        }

        @Override
        char symbol() {
            return 'q';
        }

        @Override
        void addMoves(Board board, Square from, List<Move> moves) {
            for (int columns = -1; columns <= 1; columns++) {
                for (int rows = -1; rows <= 1; rows++) {
                    if (columns != 0 || rows != 0) {
                        slide(board, from, columns, rows, moves);
                    }
                }
            }
        }
    }

    static class Board {
        private final Piece[][] squares = new Piece[8][8];
        private Color turn = Color.WHITE;

        static Board start() {
            Board board = new Board();
            for (Color color : Color.values()) {
                int row = color == Color.WHITE ? 0 : 7;
                Piece[] back = {new Rook(color), new Knight(color), new Bishop(color), new Queen(color),
                    new King(color), new Bishop(color), new Knight(color), new Rook(color)};
                for (int column = 0; column < 8; column++) {
                    board.squares[row][column] = back[column];
                    board.squares[color.homeRow()][column] = new Pawn(color);
                }
            }
            return board;
        }

        Piece pieceAt(Square square) {
            return squares[square.row()][square.column()];
        }

        void put(Square square, Piece piece) {
            squares[square.row()][square.column()] = piece;
        }

        Color turn() {
            return turn;
        }

        void play(Move move) {
            put(move.to(), pieceAt(move.from()));
            put(move.from(), null);
            turn = turn.opponent();
        }

        void undo(Move move) {
            put(move.from(), pieceAt(move.to()));
            put(move.to(), move.captured());
            turn = turn.opponent();
        }

        List<Move> moves() {
            List<Move> moves = new ArrayList<>();
            for (int row = 0; row < 8; row++) {
                for (int column = 0; column < 8; column++) {
                    Square square = new Square(column, row);
                    Piece piece = pieceAt(square);
                    if (piece != null && piece.color == turn) {
                        piece.addMoves(this, square, moves);
                    }
                }
            }
            return moves;
        }

        /** What the pieces of the side to move are worth, less those of the other. */
        int balance() {
            int balance = 0;
            for (Piece[] row : squares) {
                for (Piece piece : row) {
                    if (piece != null) {
                        balance += piece.color == turn ? piece.value() : -piece.value();
                    }
                }
            }
            return balance;
        }

        @Override
        public String toString() {
            StringBuilder text = new StringBuilder();
            for (int row = 7; row >= 0; row--) {
                for (Piece piece : squares[row]) {
                    if (piece == null) {
                        text.append('.');
                    } else {
                        char symbol = piece.symbol();
                        text.append(piece.color == Color.WHITE ? Character.toUpperCase(symbol) : symbol);
                    }
                }
                text.append('\n');
            }
            return text.toString();
        }
    }

    static long count(Board board, int depth) {
        if (depth == 0) {
            return 1;
        }
        long positions = 0;
        for (Move move : board.moves()) {
            board.play(move);
            positions += count(board, depth - 1);
            board.undo(move);
        }
        return positions;
    }

    static int search(Board board, int depth, int lowest, int highest) {
        if (depth == 0 || board.balance() < -500) {
            return board.balance();
        }
        for (Move move : board.moves()) {
            board.play(move);
            int value = -search(board, depth - 1, -highest, -lowest);
            board.undo(move);
            if (value >= highest) {
                return value;
            }
            lowest = Math.max(lowest, value);
        }
        return lowest;
    }

    static Move best(Board board, int depth) {
        Move best = null;
        int bestValue = Integer.MIN_VALUE;
        for (Move move : board.moves()) {
            board.play(move);
            int value = -search(board, depth - 1, -10_000, 10_000);
            board.undo(move);
            if (value > bestValue) {
                bestValue = value;
                best = move;
            }
        }
        return best;
    }

    public static void main(String[] args) {
        int positions = args.length > 0 ? Integer.parseInt(args[0]) : DEFAULT_POSITIONS;
        Board board = Board.start();
        for (int i = 0; i < positions; i++) {
            long found = count(board, 4);
            Move move = best(board, 4);
            System.out.println((i + 1) + ". " + move + ", one of " + board.moves().size() + " moves, "
                    + found + " positions after 4 moves");
            board.play(move);
        }
        System.out.print(board);
        System.out.println("Balance: " + board.balance());
    }
}

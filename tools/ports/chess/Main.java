import com.github.bhlangonijr.chesslib.*;
import com.github.bhlangonijr.chesslib.move.*;
import java.util.List;

public class Main {
    static long perft(Board board, int depth) {
        if (depth == 0) {
            return 1;
        }
        long nodes = 0;
        List<Move> moves = board.legalMoves();
        for (Move move : moves) {
            board.doMove(move);
            nodes += perft(board, depth - 1);
            board.undoMove();
        }
        return nodes;
    }

    public static void main(String[] args) {
        String[] fens = {
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
            "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1"};
        for (String fen : fens) {
            Board board = new Board();
            board.loadFromFen(fen);
            System.out.println(board.getFen() + " " + board.getSideToMove() + " " + perft(board, 3));
            System.out.println(board.isKingAttacked() + " " + board.isMated() + " " + board.isDraw() + " " + board.legalMoves().size());
        }
        Board board = new Board();
        board.doMove(new Move(Square.E2, Square.E4));
        board.doMove(new Move(Square.E7, Square.E5));
        board.doMove(new Move(Square.G1, Square.F3));
        System.out.println(board);
        System.out.println(board.getPiece(Square.E4) + " " + board.getHistory().size());
    }
}

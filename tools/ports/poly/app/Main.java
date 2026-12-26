package app;

import java.util.ArrayList;
import java.util.List;
import org.poly2tri.Poly2Tri;
import org.poly2tri.geometry.polygon.Polygon;
import org.poly2tri.geometry.polygon.PolygonPoint;
import org.poly2tri.triangulation.TriangulationPoint;
import org.poly2tri.triangulation.delaunay.DelaunayTriangle;
import org.poly2tri.triangulation.point.TPoint;

/** Cuts polygons into triangles, with holes and points of their own. */
public class Main {
    private static List<PolygonPoint> ring(double x, double y, double r, int n) {
        List<PolygonPoint> out = new ArrayList<>();
        for (int i = 0; i < n; i++) {
            double a = 2 * Math.PI * i / n;
            double far = i % 2 == 0 ? r : r * 0.6;
            out.add(new PolygonPoint(x + far * Math.cos(a), y + far * Math.sin(a)));
        }
        return out;
    }

    private static double area(DelaunayTriangle t) {
        TriangulationPoint a = t.points[0];
        TriangulationPoint b = t.points[1];
        TriangulationPoint c = t.points[2];
        return Math.abs((b.getX() - a.getX()) * (c.getY() - a.getY()) - (c.getX() - a.getX()) * (b.getY() - a.getY())) / 2;
    }

    private static void show(String name, Polygon polygon) {
        Poly2Tri.triangulate(polygon);
        double sum = 0;
        for (DelaunayTriangle t : polygon.getTriangles()) {
            sum += area(t);
        }
        System.out.printf("%s: %d triangles, area %.3f%n", name, polygon.getTriangles().size(), sum);
        DelaunayTriangle first = polygon.getTriangles().get(0);
        System.out.printf("  first %.2f,%.2f %.2f,%.2f %.2f,%.2f%n", first.points[0].getX(), first.points[0].getY(),
            first.points[1].getX(), first.points[1].getY(), first.points[2].getX(), first.points[2].getY());
    }

    public static void main(String[] args) {
        show("square", new Polygon(new PolygonPoint[] {new PolygonPoint(0, 0), new PolygonPoint(4, 0), new PolygonPoint(4, 4), new PolygonPoint(0, 4)}));
        show("star", new Polygon(ring(10, 10, 5, 14)));
        Polygon holed = new Polygon(ring(0, 0, 20, 24));
        holed.addHole(new Polygon(ring(2, 1, 4, 8)));
        holed.addSteinerPoint(new TPoint(-8, 0.5));
        holed.addSteinerPoint(new TPoint(0.5, -8));
        show("holed", holed);
    }
}

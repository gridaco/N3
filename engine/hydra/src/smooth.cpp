#include "n3-hydra/src/smooth.h"

#include <algorithm>
#include <cmath>
#include <memory>
#include <numeric>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>

#include <opensubdiv/bfr/refinerSurfaceFactory.h>
#include <opensubdiv/bfr/surface.h>
#include <opensubdiv/bfr/tessellation.h>
#include <opensubdiv/far/error.h>
#include <opensubdiv/far/topologyDescriptor.h>
#include <pxr/base/gf/vec3d.h>

#include "n3-hydra/src/bridge.rs.h"

using namespace OpenSubdiv;
using pxr::GfVec3d;

namespace n3::hydra {
namespace {

using Description = Far::TopologyDescriptor;
using Connecting = Far::TopologyRefinerFactory<Description>;
using Surfaces = Bfr::RefinerSurfaceFactory<>;

// Where many faces or few meet in a point, the surface is made of ever smaller pieces.
// OpenSubdiv stops after so many halvings and closes the gap with a piece that is nearly
// right. With fewer than two to this power cuts, no point is on it. Only the one in the middle
// is. With four halvings, its normal is off by less than a tenth of a degree. Its place is
// exact, except where a single sharp edge ends: there it can be off by a thousandth of the
// size of the faces around it.
constexpr int LEAST_HALVINGS = 4;

// No edge is cut more often. A cage would have to be all bends to want that.
constexpr int MOST_CUTS = 128;

thread_local std::string complaint;

void Listen() {
    // OpenSubdiv would print to the terminal.
    static const bool listens = [] {
        Far::SetErrorCallback([](Far::ErrorType, const char *text) { complaint = text; });
        Far::SetWarningCallback([](const char *) {});
        return true;
    }();
    (void)listens;
}

template <class Meaning> struct Word {
    const char *word;
    Meaning meaning;
};

// What one of USD's words is to OpenSubdiv.
template <class Meaning, size_t N>
Meaning MeaningOf(rust::Str word, const char *of, const Word<Meaning> (&known)[N]) {
    for (const auto &[candidate, meaning] : known) {
        if (std::string(word) == candidate) {
            return meaning;
        }
    }
    throw std::runtime_error("`" + std::string(word) + "` is not one of USD's words for " + of);
}

Sdc::SchemeType SchemeOf(const Cage &cage) {
    return MeaningOf<Sdc::SchemeType>(cage.scheme, "how a mesh is smoothed",
                                      {{"catmullClark", Sdc::SCHEME_CATMARK},
                                       {"loop", Sdc::SCHEME_LOOP},
                                       {"bilinear", Sdc::SCHEME_BILINEAR}});
}

Sdc::Options RulesOf(const Cage &cage) {
    using Rules = Sdc::Options;
    Rules rules;
    rules.SetVtxBoundaryInterpolation(
        MeaningOf<Rules::VtxBoundaryInterpolation>(cage.boundary, "the outline of a smooth mesh",
                                                   {{"none", Rules::VTX_BOUNDARY_NONE},
                                                    {"edgeOnly", Rules::VTX_BOUNDARY_EDGE_ONLY},
                                                    {"edgeAndCorner", Rules::VTX_BOUNDARY_EDGE_AND_CORNER}}));
    rules.SetFVarLinearInterpolation(
        MeaningOf<Rules::FVarLinearInterpolation>(cage.face_varying, "smoothing `faceVarying` values",
                                                  {{"none", Rules::FVAR_LINEAR_NONE},
                                                   {"cornersOnly", Rules::FVAR_LINEAR_CORNERS_ONLY},
                                                   {"cornersPlus1", Rules::FVAR_LINEAR_CORNERS_PLUS1},
                                                   {"cornersPlus2", Rules::FVAR_LINEAR_CORNERS_PLUS2},
                                                   {"boundaries", Rules::FVAR_LINEAR_BOUNDARIES},
                                                   {"all", Rules::FVAR_LINEAR_ALL}}));
    rules.SetTriangleSubdivision(MeaningOf<Rules::TriangleSubdivision>(
        cage.triangles, "smoothing triangles",
        {{"catmullClark", Rules::TRI_SUB_CATMARK}, {"smooth", Rules::TRI_SUB_SMOOTH}}));
    return rules;
}

// Finds out which faces of the cage are neighbors, and what is sharp.
std::unique_ptr<Far::TopologyRefiner> Connect(const Cage &cage) {
    Description mesh;
    mesh.numVertices = int(cage.smooth.size() / cage.smooth_width);
    mesh.numFaces = int(cage.counts.size());
    mesh.numVertsPerFace = cage.counts.data();
    mesh.vertIndicesPerFace = cage.corners.data();
    mesh.numCreases = int(cage.edge_sharpness.size());
    mesh.creaseVertexIndexPairs = cage.sharp_edges.data();
    mesh.creaseWeights = cage.edge_sharpness.data();
    mesh.numCorners = int(cage.point_sharpness.size());
    mesh.cornerVertexIndices = cage.sharp_points.data();
    mesh.cornerWeights = cage.point_sharpness.data();
    mesh.numHoles = int(cage.holes.size());
    mesh.holeIndices = cage.holes.data();
    std::vector<Description::FVarChannel> channels;
    for (const ByCorner &values : cage.by_corner) {
        Description::FVarChannel channel;
        channel.numValues = int(values.numbers.size() / values.width);
        channel.valueIndices = values.places.data();
        channels.push_back(channel);
    }
    mesh.numFVarChannels = int(channels.size());
    mesh.fvarChannels = channels.data();

    Listen();
    complaint = "OpenSubdiv does not say why";
    const Connecting::Options options(SchemeOf(cage), RulesOf(cage));
    std::unique_ptr<Far::TopologyRefiner> connected(Connecting::Create(mesh, options));
    if (!connected) {
        throw std::runtime_error(complaint);
    }
    return connected;
}

// Numbers that belong to points of the cage, with as many in each row.
struct Table {
    std::vector<double> numbers;
    int width = 0;

    Table() = default;
    Table(rust::Slice<const float> given, size_t width) : numbers(given.begin(), given.end()), width(int(width)) {}
};

// What a table becomes on one face of the cage.
class Patch {
  public:
    // Only takes the first numbers of each row.
    void Take(const Bfr::Surface<double> &surface, const Table &table, int width) {
        surface_ = &surface;
        width_ = width;
        controls_.resize(size_t(surface.GetNumPatchPoints()) * width);
        surface.PreparePatchPoints(table.numbers.data(), {width, table.width}, controls_.data(), width);
    }

    void At(const double *uv, double *value) const { surface_->Evaluate(uv, controls_.data(), width_, value); }

    void At(const double *uv, double *value, double *du, double *dv) const {
        surface_->Evaluate(uv, controls_.data(), width_, value, du, dv);
    }

  private:
    const Bfr::Surface<double> *surface_ = nullptr;
    std::vector<double> controls_;
    int width_ = 0;
};

// Has length one, or zero where the surface does not have a direction.
GfVec3d Normal(const GfVec3d &du, const GfVec3d &dv) {
    const GfVec3d across = GfCross(du, dv);
    const double length = across.GetLength();
    return length > 1e-9 * du.GetLength() * dv.GetLength() ? across / length : GfVec3d(0.0);
}

rust::Vec<float> Floats(const std::vector<float> &numbers) { return floats({numbers.data(), numbers.size()}); }

// Makes the finer mesh, one face of the cage after the other.
class Smoother {
  public:
    explicit Smoother(const Cage &cage);
    Finer Make();

  private:
    // The points along an edge, without its ends.
    struct Line {
        int first = -1;
        // The point of the cage where it starts.
        int from = -1;
    };

    // A point on the face that is being measured.
    struct Spot {
        GfVec3d place, du, dv, normal;
        double uv[2];
    };

    bool IsSmooth(int edge) const;
    int Group(int corner);
    void Join();
    void Measure();
    void LookAt(Spot &spot) const;
    int CutsForNormals(int corner, const Spot &from, const Spot &to);
    bool BendsEvenly(const Spot &from, const Spot &middle, const Spot &to) const;
    void Decide();
    Bfr::Tessellation Pattern(int face) const;
    size_t Triangles() const;

    GfVec3d Look(const double *uv);
    int Add(const double *uv, int twin = -1);
    int Share(int point, const double *uv);
    void Cut(int face);

    const Cage &cage_;
    const std::unique_ptr<Far::TopologyRefiner> connected_;
    const Far::TopologyLevel &level_;
    std::optional<Surfaces> surfaces_;
    const Table smooth_, linear_;
    std::vector<Table> by_corner_;
    // The place of each face's first corner in the list of corners.
    std::vector<int> first_corner_;

    // How far the middle of an edge would be off if the edge were not cut, and the middle of
    // a face with four corners if only its edges were straight.
    std::vector<double> bends_, twists_;
    double off_;
    // How often an edge has to be cut because of the normals. Zero: nobody has asked yet.
    std::vector<int> turns_;
    std::vector<Spot> spots_, more_spots_;
    std::vector<int> cuts_;

    // Corners of the cage with the same root get one point.
    std::vector<int> groups_;
    // The points at the corners, by the root of their group, and the first one at each point
    // of the cage.
    std::vector<int> group_points_, cage_points_;
    std::vector<Line> lines_;

    // The face that is being cut.
    Bfr::Surface<double> smooth_surface_, linear_surface_;
    std::vector<Bfr::Surface<double>> corner_surfaces_;
    Patch smooth_patch_, linear_patch_, corner_patch_;
    std::vector<double> value_, du_, dv_, uv_, corner_values_;
    std::vector<int> points_, facets_;

    // What has been made.
    std::vector<float> out_smooth_, out_normals_, out_linear_;
    std::vector<std::vector<float>> out_by_corner_;
    std::vector<int> out_corners_, out_faces_;
};

Smoother::Smoother(const Cage &cage)
    : cage_(cage), connected_(Connect(cage)), level_(connected_->GetLevel(0)), smooth_(cage.smooth, cage.smooth_width),
      linear_(cage.linear, cage.linear_width), off_(cage.off), corner_surfaces_(cage.by_corner.size()),
      value_(std::max(cage.smooth_width, cage.linear_width)), du_(cage.smooth_width), dv_(cage.smooth_width),
      out_by_corner_(cage.by_corner.size()) {
    for (const ByCorner &values : cage.by_corner) {
        by_corner_.emplace_back(rust::Slice<const float>(values.numbers.data(), values.numbers.size()), values.width);
    }
    first_corner_.push_back(0);
    for (const int count : cage.counts) {
        first_corner_.push_back(first_corner_.back() + count);
    }
}

// Whether the surface has one normal on this edge, and not one for each side.
bool Smoother::IsSmooth(int edge) const {
    return connected_->GetSchemeType() != Sdc::SCHEME_BILINEAR && level_.GetEdgeFaces(edge).size() == 2 &&
           !level_.IsEdgeNonManifold(edge) && !Sdc::Crease::IsInfinite(level_.GetEdgeSharpness(edge));
}

int Smoother::Group(int corner) {
    while (groups_[corner] != corner) {
        corner = groups_[corner] = groups_[groups_[corner]];
    }
    return corner;
}

// Finds the corners of the cage around which the surface is smooth.
void Smoother::Join() {
    groups_.resize(cage_.corners.size());
    std::iota(groups_.begin(), groups_.end(), 0);
    const auto join = [&](int one, int other) {
        // Every face has its own normal at a sharp point, although the edges are smooth.
        if (!Sdc::Crease::IsInfinite(level_.GetVertexSharpness(cage_.corners[one]))) {
            groups_[Group(one)] = Group(other);
        }
    };
    for (int edge = 0; edge < level_.GetNumEdges(); ++edge) {
        if (!IsSmooth(edge)) {
            continue;
        }
        int starts[2], ends[2];
        for (int side = 0; side < 2; ++side) {
            const int face = level_.GetEdgeFaces(edge)[side];
            const int corner = level_.GetEdgeFaceLocalIndices(edge)[side];
            starts[side] = first_corner_[face] + corner;
            ends[side] = first_corner_[face] + (corner + 1) % cage_.counts[face];
        }
        // Neighbors go along their edge in opposite directions.
        join(starts[0], ends[1]);
        join(ends[0], starts[1]);
    }
}

// Finds out how much the surface bends. Along an edge it is close to a cubic curve, which is
// known from its ends and the speed there. Its middle is off a straight line by an eighth of
// the acceleration.
void Smoother::Measure() {
    bends_.assign(level_.GetNumEdges(), 0.0);
    twists_.assign(level_.GetNumFaces(), 0.0);
    turns_.assign(level_.GetNumEdges(), 0);
    std::vector<Spot> ends;
    for (int face = 0; face < level_.GetNumFaces(); ++face) {
        if (!surfaces_->InitVertexSurface(face, &smooth_surface_)) {
            continue;
        }
        smooth_patch_.Take(smooth_surface_, smooth_, 3);
        const auto parameters = smooth_surface_.GetParameterization();
        const int size = parameters.GetFaceSize();
        ends.resize(size);
        for (int corner = 0; corner < size; ++corner) {
            parameters.GetVertexCoord(corner, ends[corner].uv);
            LookAt(ends[corner]);
        }
        for (int corner = 0; corner < size; ++corner) {
            const int edge = level_.GetFaceEdges(face)[corner];
            const Spot &from = ends[corner], &to = ends[(corner + 1) % size];
            // In a face with many corners, each corner has parameters of its own.
            double early[2], late[2];
            parameters.GetEdgeCoord(corner, 0.25, early);
            parameters.GetEdgeCoord(corner, 0.75, late);
            const GfVec3d start = 4.0 * ((early[0] - from.uv[0]) * from.du + (early[1] - from.uv[1]) * from.dv);
            const GfVec3d stop = 4.0 * ((to.uv[0] - late[0]) * to.du + (to.uv[1] - late[1]) * to.dv);
            const GfVec3d way = to.place - from.place;
            // An outline shows every bend. Inside the surface only those out of it count.
            const bool is_outline = !IsSmooth(edge);
            const auto seen = [&](const GfVec3d &acceleration, const GfVec3d &normal) {
                return is_outline ? (acceleration - acceleration.GetProjection(way.GetNormalized())).GetLength()
                                  : std::abs(acceleration * normal);
            };
            const double bend = std::max(seen(6.0 * way - 4.0 * start - 2.0 * stop, from.normal),
                                         seen(2.0 * start + 4.0 * stop - 6.0 * way, to.normal));
            bends_[edge] = std::max(bends_[edge], bend / 8.0);
            // Where the surface is smooth, both sides have the same normals.
            if (is_outline || turns_[edge] == 0) {
                turns_[edge] = std::max(turns_[edge], CutsForNormals(corner, from, to));
            }
        }
        if (parameters.GetType() == Bfr::Parameterization::QUAD) {
            const GfVec3d twist = ends[0].place - ends[1].place + ends[2].place - ends[3].place;
            const GfVec3d normal = ends[0].normal + ends[1].normal + ends[2].normal + ends[3].normal;
            twists_[face] = std::abs(twist * normal.GetNormalized()) / 4.0;
        }
    }
}

void Smoother::LookAt(Spot &spot) const {
    smooth_patch_.At(spot.uv, spot.place.data(), spot.du.data(), spot.dv.data());
    spot.normal = Normal(spot.du, spot.dv);
}

// Light falls on a triangle as if the surface bent evenly from one corner to the next. But
// beside a narrow face, a wide one does all its bending at that end: people put narrow faces
// along an edge to keep it tight. This says how often the edge of a face has to be cut until
// that shows no more.
int Smoother::CutsForNormals(int corner, const Spot &from, const Spot &to) {
    const auto parameters = smooth_surface_.GetParameterization();
    const auto look = [&](double part) {
        Spot spot;
        parameters.GetEdgeCoord(corner, part, spot.uv);
        LookAt(spot);
        return spot;
    };
    int cuts = cage_.least;
    spots_.assign(1, from);
    for (int cut = 1; cut < cuts; ++cut) {
        spots_.push_back(look(double(cut) / cuts));
    }
    spots_.push_back(to);
    for (; 2 * cuts <= MOST_CUTS; cuts *= 2) {
        bool is_even = true;
        more_spots_.clear();
        for (int piece = 0; piece < cuts; ++piece) {
            const Spot middle = look((piece + 0.5) / cuts);
            is_even &= BendsEvenly(spots_[piece], middle, spots_[piece + 1]);
            more_spots_.push_back(spots_[piece]);
            more_spots_.push_back(middle);
        }
        if (is_even) {
            break;
        }
        more_spots_.push_back(to);
        spots_.swap(more_spots_);
    }
    return cuts;
}

bool Smoother::BendsEvenly(const Spot &from, const Spot &middle, const Spot &to) const {
    const GfVec3d way = to.place - from.place;
    const double length = way.GetLength();
    const double part = length > 0.0 ? (middle.place - from.place) * way / (length * length) : 0.0;
    const GfVec3d blended = GfLerp(std::clamp(part, 0.0, 1.0), from.normal, to.normal).GetNormalized();
    const double off = (blended - middle.normal).GetLength();
    return off * std::min(1.0, length / cage_.seen) <= cage_.turned;
}

// Decides how often each edge is cut. Both faces at an edge have to do it alike, or there
// would be gaps.
void Smoother::Decide() {
    const int least = cage_.least;
    cuts_.assign(level_.GetNumEdges(), least);
    if (Triangles() >= cage_.most) {
        return;
    }
    Measure();
    // Half as long pieces are off by a quarter as much, and so are their normals.
    double fewer = 1.0;
    const auto decide = [&] {
        for (int edge = 0; edge < level_.GetNumEdges(); ++edge) {
            const double cuts = std::ceil(std::max(std::sqrt(bends_[edge] / off_), turns_[edge] * fewer));
            cuts_[edge] = cuts > least ? int(std::min(cuts, double(MOST_CUTS))) : least;
        }
    };
    decide();
    while (Triangles() > cage_.most) {
        off_ *= 1.5;
        fewer /= std::sqrt(1.5);
        decide();
    }
}

// How a face is cut into triangles when its edges are cut as decided.
Bfr::Tessellation Smoother::Pattern(int face) const {
    const auto edges = level_.GetFaceEdges(face);
    const int size = edges.size();
    const Bfr::Parameterization parameters(connected_->GetSchemeType(), size);
    std::vector<int> cuts;
    cuts.reserve(size + 2);
    for (const int edge : edges) {
        cuts.push_back(cuts_[edge]);
    }
    if (parameters.GetType() != Bfr::Parameterization::QUAD) {
        cuts.push_back(*std::max_element(cuts.begin(), cuts.end()));
        return {parameters, size + 1, cuts.data()};
    }
    int one = std::max(cuts[0], cuts[2]), other = std::max(cuts[1], cuts[3]);
    if (!twists_.empty()) {
        // Between straight edges a face can still be twisted.
        const double more = std::sqrt(twists_[face] / off_ / (one * other));
        if (more > 1.0) {
            one = std::min(int(std::ceil(one * more)), MOST_CUTS);
            other = std::min(int(std::ceil(other * more)), MOST_CUTS);
        }
    }
    // Without a row of points inside, all triangles would meet in the middle, far from a
    // surface that bends. Only between equal edges none is needed.
    const bool is_strip = cuts[0] == one && cuts[2] == one && cuts[1] == other && cuts[3] == other;
    cuts.push_back(is_strip ? one : std::max(one, 2));
    cuts.push_back(is_strip ? other : std::max(other, 2));
    return {parameters, size + 2, cuts.data()};
}

size_t Smoother::Triangles() const {
    size_t triangles = 0;
    for (int face = 0; face < level_.GetNumFaces(); ++face) {
        triangles += Pattern(face).GetNumFacets();
    }
    return triangles;
}

// Works out a point of the face that is being cut, and returns its normal.
GfVec3d Smoother::Look(const double *uv) {
    smooth_patch_.At(uv, value_.data(), du_.data(), dv_.data());
    GfVec3d normal = Normal(GfVec3d(du_.data()), GfVec3d(dv_.data()));
    if (normal == GfVec3d(0.0)) {
        // Where an outline goes straight on at the corner of a face, both directions are the
        // same. The same happens where a side has shrunk to a point. Nearby they are not.
        const auto parameters = smooth_surface_.GetParameterization();
        double middle[2], nearby[2];
        parameters.GetCenterCoord(middle);
        for (int i = 0; i < 2; ++i) {
            // In a face with many corners, each corner has a square of its own.
            const double from = parameters.HasSubFaces() ? std::floor(uv[i]) + 0.5 : middle[i];
            nearby[i] = uv[i] + (from - uv[i]) / 1000.0;
        }
        std::vector<double> value(value_.size());
        smooth_patch_.At(nearby, value.data(), du_.data(), dv_.data());
        normal = Normal(GfVec3d(du_.data()), GfVec3d(dv_.data()));
    }
    return cage_.left_handed ? -normal : normal;
}

// Adds a point and says its number. A twin is in the same place, but on another side of a
// sharp edge, so only the normal is different.
int Smoother::Add(const double *uv, int twin) {
    const int point = int(out_normals_.size() / 3);
    const GfVec3d normal = Look(uv);
    out_normals_.insert(out_normals_.end(), normal.data(), normal.data() + 3);
    for (int number = 0; number < smooth_.width; ++number) {
        // Not worked out from this side again, because a tiny gap is a gap too.
        out_smooth_.push_back(twin < 0 ? float(value_[number]) : out_smooth_[size_t(twin) * smooth_.width + number]);
    }
    if (linear_.width > 0) {
        linear_patch_.At(uv, value_.data());
        out_linear_.insert(out_linear_.end(), value_.begin(), value_.begin() + linear_.width);
    }
    return point;
}

// Uses a point that another face has made.
int Smoother::Share(int point, const double *uv) {
    float *normal = &out_normals_[size_t(point) * 3];
    if (normal[0] == 0.0f && normal[1] == 0.0f && normal[2] == 0.0f) {
        // The other face has shrunk to a line here. This one may know better.
        std::copy_n(Look(uv).data(), 3, normal);
    }
    return point;
}

void Smoother::Cut(int face) {
    if (!surfaces_->InitSurfaces(face, &smooth_surface_, corner_surfaces_.data(), nullptr,
                                 int(corner_surfaces_.size()), linear_.width > 0 ? &linear_surface_ : nullptr)) {
        // It is a hole, or at an outline that is not to be shown.
        return;
    }
    smooth_patch_.Take(smooth_surface_, smooth_, smooth_.width);
    if (linear_.width > 0) {
        linear_patch_.Take(linear_surface_, linear_, linear_.width);
    }
    const Bfr::Tessellation pattern = Pattern(face);
    uv_.resize(size_t(pattern.GetNumCoords()) * 2);
    pattern.GetCoords(uv_.data());

    // The pattern first goes around the face, then inside.
    points_.clear();
    const auto uv = [&] { return &uv_[points_.size() * 2]; };
    const auto corners = level_.GetFaceVertices(face);
    for (int corner = 0; corner < corners.size(); ++corner) {
        int &shared = group_points_[Group(first_corner_[face] + corner)];
        int &twin = cage_points_[corners[corner]];
        if (shared < 0) {
            shared = Add(uv(), twin);
            twin = twin < 0 ? shared : twin;
            points_.push_back(shared);
        } else {
            points_.push_back(Share(shared, uv()));
        }
        const int edge = level_.GetFaceEdges(face)[corner];
        const int count = cuts_[edge] - 1;
        Line &line = lines_[edge];
        const bool is_new = line.first < 0;
        if (is_new) {
            line = {int(out_normals_.size() / 3), corners[corner]};
        }
        for (int step = 0; step < count; ++step) {
            const int known = line.first + (line.from == corners[corner] ? step : count - 1 - step);
            points_.push_back(is_new ? Add(uv()) : IsSmooth(edge) ? Share(known, uv()) : Add(uv(), known));
        }
    }
    while (int(points_.size()) < pattern.GetNumCoords()) {
        points_.push_back(Add(uv()));
    }

    facets_.resize(size_t(pattern.GetNumFacets()) * 3);
    pattern.GetFacets(facets_.data());
    for (const int point : facets_) {
        out_corners_.push_back(points_[point]);
    }
    out_faces_.insert(out_faces_.end(), pattern.GetNumFacets(), face);
    for (size_t list = 0; list < corner_surfaces_.size(); ++list) {
        const int width = by_corner_[list].width;
        corner_patch_.Take(corner_surfaces_[list], by_corner_[list], width);
        corner_values_.resize(points_.size() * width);
        for (size_t point = 0; point < points_.size(); ++point) {
            corner_patch_.At(&uv_[point * 2], &corner_values_[point * width]);
        }
        for (const int point : facets_) {
            const auto value = corner_values_.begin() + size_t(point) * width;
            out_by_corner_[list].insert(out_by_corner_[list].end(), value, value + width);
        }
    }
}

Finer Smoother::Make() {
    Bfr::SurfaceFactory::Options options;
    surfaces_.emplace(*connected_, options.SetApproxLevelSmooth(LEAST_HALVINGS));
    Decide();
    const int most = *std::max_element(cuts_.begin(), cuts_.end());
    const int halvings = int(std::ceil(std::log2(most)));
    if (halvings > LEAST_HALVINGS) {
        surfaces_.emplace(*connected_, options.SetApproxLevelSmooth(halvings));
    }

    Join();
    group_points_.assign(groups_.size(), -1);
    cage_points_.assign(level_.GetNumVertices(), -1);
    lines_.resize(level_.GetNumEdges());
    for (int face = 0; face < level_.GetNumFaces(); ++face) {
        Cut(face);
    }

    Finer out{};
    out.corners = ints({out_corners_.data(), out_corners_.size()});
    out.faces = places({out_faces_.data(), out_faces_.size()});
    out.smooth = Floats(out_smooth_);
    out.normals = Floats(out_normals_);
    out.linear = Floats(out_linear_);
    for (size_t list = 0; list < out_by_corner_.size(); ++list) {
        ByCorner values{};
        values.width = cage_.by_corner[list].width;
        values.numbers = Floats(out_by_corner_[list]);
        out.by_corner.push_back(std::move(values));
    }
    for (size_t crease = 0; crease < cage_.edge_sharpness.size(); ++crease) {
        const int edge = level_.FindEdge(cage_.sharp_edges[2 * crease], cage_.sharp_edges[2 * crease + 1]);
        out.lost_edges += edge == Far::INDEX_INVALID;
    }
    return out;
}

} // namespace

Finer smooth(const Cage &cage) { return Smoother(cage).Make(); }

} // namespace n3::hydra

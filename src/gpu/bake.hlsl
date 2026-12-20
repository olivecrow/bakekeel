// The structured buffer layouts and slots are paired with src/gpu/mod.rs.
// One lane owns a spatial sample. Combine lanes in CPU face and sample order.
struct Node {
    float3 lo; uint skip;
    float3 hi; uint first;
    float3 axis; float sine;
    uint end;
};
struct Triangle { float3 a; uint group; float3 e; float3 f; };
struct Triple { float3 a; float3 b; float3 c; };
struct Cluster { float3 lo; uint skip; float3 hi; uint root; };
struct Patch { float3 lo; float3 hi; float sine; };
struct Low {
    Triple p, n, tangent, aux;
    float handedness;
    uint root, objectIndex, flags, component;
    float2 origin, du, dv;
    uint4 bounds;
};
struct Output {
    float3 normalTS, normalOS;
    float ao, curvature, thickness;
    uint face, count, errors;
};

StructuredBuffer<Node> nodes : register(t0);
StructuredBuffer<Triangle> triangles : register(t1);
StructuredBuffer<Triple> shading : register(t2);
StructuredBuffer<Cluster> clusters : register(t3);
StructuredBuffer<Patch> patches : register(t4);
StructuredBuffer<float3> directions : register(t5);
StructuredBuffer<Low> low : register(t6);
StructuredBuffer<uint2> ranges : register(t7);
StructuredBuffer<uint> faceIds : register(t8);
StructuredBuffer<Triple> normalToObject : register(t10);
StructuredBuffer<Triple> mappedNormals : register(t11);
RWStructuredBuffer<uint3> result : register(u0);
static const uint TANGENT = 1, OBJECT = 2, SCALARS = 4;
cbuffer Settings : register(b0) {
    uint width, height, startRow, pixels;
    uint axisSamples, rays, planes, numClusters;
    float front, rear, reach, radius;
    float thicknessRange, bias;
    uint patchSize, startPixel;
};

static const uint NONE = 0xffffffffu;
static const uint PRIMARY = 0, SECONDARY = 1, EXIT_RAY = 2;

float scalar(float3 a, float3 b) {
    return a.x*b.x + a.y*b.y + a.z*b.z;
}
float3 wedge(float3 a, float3 b) {
    return a.yzx*b.zxy - a.zxy*b.yzx;
}
float3 interpolate3(Triple v, float2 uv) {
    return v.a + (v.b-v.a)*uv.x + (v.c-v.a)*uv.y;
}
// A reciprocal multiply alone can move a near-edge intersection or
// change a quantizer tie. Refine the quotient with the residual.
float divide(float x, float y) {
    float inv = 1.0/y;
    float q = x/y;
    q = mad(mad(-q,y,x),inv,q);
    return mad(mad(-q,y,x),inv,q);
}
float magnitude(float3 v) {
    float m = scalar(v,v);
    // For squared lengths close to one, rounding sqrt down at a halfway
    // linear estimate is exact: the negative quadratic term is < 0.5 ulp.
    if (abs(m-1.0)<0.00025)
        return asfloat((asuint(m)+0x3f800000u)>>1);
    float q = sqrt(m);
    return mad(mad(-q,q,m),0.5/q,q);
}
float3 unitVector(float3 v) {
    return v * divide(1.0, magnitude(v));
}
void frame(float3 n, out float3 u, out float3 v) {
    float s = asfloat((asuint(n.z) & 0x80000000u) | 0x3f800000u);
    float a = divide(-1.0, s + n.z);
    float b = n.x*n.y*a;
    u = float3(1.0+s*n.x*n.x*a, s*b, -s*n.x);
    v = float3(b, s+n.y*n.y*a, -n.y);
}
bool intersects(float3 lo, float3 hi, float3 o, float3 inv, float nearT, float farT) {
    float3 a = (lo-o)*inv, b = (hi-o)*inv;
    float3 left = min(a,b), right = max(a,b);
    return max(max(left.x,left.y),max(left.z,nearT)) <= min(min(right.x,right.y),min(right.z,farT));
}

struct Hit { float2 uv; float t; uint id, back; };

// A threaded BVH uses skip links instead of a per-lane traversal stack.
// Primary projections prefer a front face even when a backface is closer.
Hit trace(uint root, float3 o, float3 d, float nearT, float limit, uint mode, uint group) {
    Hit h = (Hit)0;
    h.t = limit;
    h.id = NONE;
    float3 inv = clamp(1.0/d, -1e28, 1e28);
    uint stop = nodes[root].skip;
    [loop] for (uint i=root; i<stop;) {
        Node n = nodes[i];
        if (!intersects(n.lo,n.hi,o,inv,nearT,h.t) || (mode==SECONDARY && scalar(n.axis,d)>n.sine)) {
            i = n.skip;
            continue;
        }
        ++i;
        [loop] for (uint j=n.first; j<n.end; ++j) {
            Triangle tri = triangles[j];
            float3 q = wedge(d,tri.f);
            float det = scalar(tri.e,q);
            if (det==0 || (mode==SECONDARY && det<0) ||
                (mode==EXIT_RAY && (group!=tri.group || det>0))) continue;
            float3 r = o - tri.a;
            float u = divide(scalar(r,q),det);
            if (u < -1e-6 || u > 1.000001) continue;
            float3 s = wedge(r,tri.e);
            float v = divide(scalar(d,s),det);
            if (v < -1e-6 || u+v > 1.000001) continue;
            float t = divide(scalar(tri.f,s),det);
            if (t>=nearT && t<=h.t) {
                if (mode==PRIMARY && det<0) {
                    h.back = 1;
                    continue;
                }
                h.id = j;
                h.t = t;
                h.uv = float2(u,v);
            }
        }
    }
    return h;
}

// The top-level tree includes all High meshes, including other texture sets.
// A failed primary may query other pairs for diagnostics only.
Hit scene(float3 o, float3 d, float nearT, float limit, uint excluded) {
    Hit h = (Hit)0;
    h.id = NONE;
    h.t = limit;
    float3 inv = clamp(1.0/d, -1e28, 1e28);
    [loop] for (uint i=0; i<numClusters;) {
        Cluster c = clusters[i];
        if (!intersects(c.lo,c.hi,o,inv,nearT,h.t)) {
            i = c.skip;
            continue;
        }
        if (c.root!=NONE && c.root!=excluded) {
            Hit other = trace(c.root,o,d,nearT,h.t,SECONDARY,0);
            if (other.id!=NONE) h = other;
        }
        ++i;
    }
    return h;
}

#ifdef BAKE_DXR
RaytracingAccelerationStructure hardwareScene : register(t9);

float rayDistance(float3 pos, float3 d) {
    RayDesc r;
    r.Origin = pos;
    r.Direction = d;
    r.TMin = bias;
    r.TMax = reach;
    RayQuery<RAY_FLAG_FORCE_OPAQUE | RAY_FLAG_CULL_BACK_FACING_TRIANGLES | RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES> query;
    query.TraceRayInline(hardwareScene,RAY_FLAG_NONE,255,r);
    while(query.Proceed()) {}
    if (query.CommittedStatus()!=COMMITTED_TRIANGLE_HIT) return reach;

    // DXR selects the closest triangle. Evaluate its distance using the same
    // arithmetic as trace() to avoid 16-bit quantization changes on flat faces.
    // The BLAS contains one geometry in the order of the triangle buffer.
    Triangle tri = triangles[query.CommittedPrimitiveIndex()];
    float det = scalar(tri.e, wedge(d,tri.f));
    if (det>0) {
        float t = divide(scalar(tri.f,wedge(pos-tri.a,tri.e)),det);
        if (t>=bias && t<=reach) return t;
    }
    return query.CommittedRayT();
}
#endif

float occlusion(float3 pos, float3 normal, uint id, uint sampleId, uint rotation) {
    uint stride = axisSamples*axisSamples;
    uint total = stride*rays;
    uint count = total;
    Node root = nodes[0];
    float bound = root.sine;
    if (numClusters==0) {
        if (patchSize!=0 && id!=NONE) {
            Patch p = patches[id/patchSize];
            if (all(pos>=p.lo) && all(pos<=p.hi)) bound = p.sine;
        }
        float a = min(scalar(root.axis,normal),1.0);
        if (a>bound) {
            float upper = a*bound + sqrt(max(0.0,(1.0-a*a)*(1.0-bound*bound))) + 0.001;
            count = min(total, (uint)ceil((upper*upper)*total));
        }
    }
    float3 u, v;
    frame(normal,u,v);
    if (rotation==1) { u=-u; v=-v; }
    else if (rotation==2) { float3 prev=u; u=v; v=-prev; }
    else if (rotation==3) { float3 prev=u; u=-v; v=prev; }
    float sum = 0;
    [loop] for (uint i=sampleId; i<count; i+=stride) {
        float3 dir = directions[i];
        float3 d = u*dir.x + v*dir.y + normal*dir.z;
#ifdef BAKE_DXR
        if (numClusters!=0 || scalar(root.axis,d)<=bound)
            sum += reach - rayDistance(pos,d);
#else
        if (numClusters==0) {
            if (scalar(root.axis,d) <= bound)
                sum += reach - trace(0,pos,d,bias,reach,SECONDARY,0).t;
        } else {
            sum += reach - scene(pos,d,bias,reach,NONE).t;
        }
#endif
    }
    return 1.0 - divide(sum,(reach-bias)*rays);
}

float curvatureAt(uint root, float3 pos, float3 n) {
    float3 u,v;
    frame(n,u,v);
    float sum = 0;
    [loop] for (uint i=0; i<4; ++i) {
        float3 d = i==0 ? u : i==1 ? v : i==2 ? -u : -v;
        Hit h = trace(root,pos+(n+d)*radius,-n,0,2.0*radius,SECONDARY,0);
        if (h.id!=NONE)
            sum += scalar(unitVector(interpolate3(shading[h.id],h.uv))-n,d);
    }
    return 0.5 + sum*0.125;
}

void shade(inout Output pixel, Low f, float2 uv, uint sampleId, uint rotation) {
    float3 pos = interpolate3(f.p,uv);
    float3 n = unitVector(interpolate3(f.n,uv));
    // Take the exact surface point even when another sheet is close.
    bool selfBake = (f.flags & 2u)!=0;
    bool relief = (f.flags & 4u)!=0;
    float3 normal = n;
    float3 mapped = n;
    float3 p = pos;
    uint triangleId = NONE;
    uint component = f.component;
    if (!selfBake) {
        float3 o = pos + n*front;
        float3 d = -n;
        float limit = front+rear;
        if ((f.flags & 1u)!=0) {
            o = interpolate3(f.aux,uv);
            float3 ray = pos-o;
            d = unitVector(ray);
            limit = magnitude(ray)+rear;
        }
        Hit h = trace(f.root,o,d,0,limit,PRIMARY,0);
        // Four byte-sized counters cannot overflow with at most 64 samples.
        if (h.id==NONE) {
            if (h.back!=0) pixel.errors += 0x10000u;
            else if (scene(o,d,0,limit,f.root).id!=NONE) pixel.errors += 0x100u;
            else pixel.errors += 1;
            return;
        }
        normal = unitVector(interpolate3(shading[h.id],h.uv));
        mapped = normal;
        [branch] if (relief) mapped = unitVector(interpolate3(mappedNormals[h.id],h.uv));
        p = o+d*h.t;
        triangleId = h.id;
        component = triangles[h.id].group;
    } else if (relief) {
        mapped = unitVector(interpolate3(f.aux,uv));
    }
    // The output direction never feeds AO, curvature or exit rays.
    if ((planes & TANGENT)!=0 && selfBake && all(mapped==n)) {
        pixel.normalTS += float3(0,0,1);
    } else if ((planes & TANGENT)!=0) {
        float3 t = interpolate3(f.tangent,uv);
        t = unitVector(t-n*scalar(t,n));
        float3 b = wedge(n,t)*f.handedness;
        pixel.normalTS += float3(scalar(t,mapped),scalar(b,mapped),scalar(n,mapped));
    }
    if ((planes & OBJECT)!=0) {
        float3 local = mapped;
        if (f.objectIndex!=NONE) {
            Triple m = normalToObject[f.objectIndex];
            local = unitVector(m.a*mapped.x + m.b*mapped.y + m.c*mapped.z);
        }
        pixel.normalOS += local;
    }
    if (rays!=0) pixel.ao += occlusion(p,normal,triangleId,sampleId,rotation);
    if (radius>0) pixel.curvature += curvatureAt(f.root,p,normal);
    if (thicknessRange>0) {
        Hit back = trace(f.root,p,-normal,0,3.402823466e38,EXIT_RAY,component);
        if (back.id==NONE) pixel.errors += 0x1000000u;
        else pixel.thickness += min(1.0,divide(back.t,thicknessRange));
    }
}

groupshared Output partial[64];

#ifdef BAKE_DXR
[RootSignature("RootConstants(num32BitConstants=16,b0),SRV(t0),SRV(t1),SRV(t2),SRV(t3),SRV(t4),SRV(t5),SRV(t6),SRV(t7),SRV(t8),SRV(t9),SRV(t10),SRV(t11),UAV(u0)")]
#endif
[numthreads(64,1,1)]
void bake(uint3 groupId : SV_GroupID, uint lane : SV_GroupIndex) {
    uint total = axisSamples*axisSamples;
    uint groupPixels = 64/total;
    uint pixelId = lane/total;
    uint k = lane%total;
    uint idx = startPixel + groupId.x*groupPixels + pixelId;
    bool active = pixelId<groupPixels && idx<pixels;
    Output sampleData = (Output)0;
    sampleData.face = NONE;
    if (active) {
        uint x = idx%width, dy = idx/width, y = startRow+dy;
        uint2 range = ranges[(dy/16)*((width+15)/16)+x/16];
        uint rotation = (x&1) + 2*(y&1);
        float2 offset = float2(k%axisSamples,k/axisSamples) + 0.5;
        float2 coord = float2(x,height-1-y) + float2(divide(offset.x,axisSamples),divide(offset.y,axisSamples));
        [loop] for (uint j=range.x; j<range.y; ++j) {
            uint face = faceIds[j];
            Low f = low[face];
            if (x<f.bounds.x || x>=f.bounds.z || y<f.bounds.y || y>=f.bounds.w) continue;
            float2 q = coord - f.origin;
            float2 uv = float2(q.x*f.du.x+q.y*f.du.y, q.x*f.dv.x+q.y*f.dv.y);
            if (min(uv.x,uv.y) >= -1e-7 && uv.x+uv.y <= 1.0000001) {
                sampleData.face = face;
                sampleData.count = 1;
                shade(sampleData,f,uv,k,rotation);
                break;
            }
        }
    }
    partial[lane] = sampleData;
    GroupMemoryBarrierWithGroupSync();
    if (!active || k!=0) return;
    // Shared edges can split a pixel across faces. Face IDs follow insertion order.
    // Most pixels need only one pass. Skip uncovered samples (NONE).
    Output pixel = (Output)0;
    uint faceId = NONE;
    [loop] for (uint i=0; i<total; ++i) faceId=min(faceId, partial[lane+i].face);
    [loop] while (faceId!=NONE) {
        uint next = NONE;
        [loop] for (uint t=0; t<total; ++t) {
            Output v = partial[lane+t];
            if (v.face==faceId) {
                pixel.normalTS += v.normalTS;
                pixel.normalOS += v.normalOS;
                pixel.ao += v.ao;
                pixel.curvature += v.curvature;
                pixel.thickness += v.thickness;
                pixel.face = v.face;
                pixel.errors += v.errors;
                ++pixel.count;
            } else if (v.face>faceId) next = min(next,v.face);
        }
        faceId = next;
    }
    // Consecutive planes include only the requested sums. See Constants::band.
    result[idx] = uint3(pixel.face,pixel.count,pixel.errors);
    uint dst = idx + pixels;
    if ((planes & TANGENT)!=0) {
        result[dst] = asuint(pixel.normalTS);
        dst += pixels;
    }
    if ((planes & OBJECT)!=0) {
        result[dst] = asuint(pixel.normalOS);
        dst += pixels;
    }
    if ((planes & SCALARS)!=0)
        result[dst] = asuint(float3(pixel.ao,pixel.curvature,pixel.thickness));
}

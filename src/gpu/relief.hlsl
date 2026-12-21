// Jacobi-preconditioned conjugate gradients over a sparse surface graph.
// All three axes share one convergence criterion. State stores r.z, the
// tolerance, alpha, beta, termination (0 running, 1 solved, -1 failed).
#ifdef BAKE_DXR
#define KERNEL [RootSignature("RootConstants(num32BitConstants=4,b0),SRV(t0),SRV(t1),SRV(t2),SRV(t3),UAV(u0),UAV(u1),UAV(u2),UAV(u3),UAV(u4),UAV(u5),UAV(u6)")]
#else
#define KERNEL
#endif
#define GROUP 256
cbuffer Control : register(b0) { uint N, blocks; uint2 interval; };
StructuredBuffer<uint2> ranges : register(t0);
StructuredBuffer<uint3> edges : register(t1);
StructuredBuffer<double2> diag : register(t2);
StructuredBuffer<double3> rhs : register(t3);
RWStructuredBuffer<double3> X : register(u0);
RWStructuredBuffer<double3> R : register(u1);
RWStructuredBuffer<double3> P : register(u2);
RWStructuredBuffer<double3> AP : register(u3);
RWStructuredBuffer<double> partials : register(u4);
RWStructuredBuffer<double> state : register(u5);
RWStructuredBuffer<double> D : register(u6);
groupshared double accum[GROUP];
double reduce(uint lane,double v) {
    accum[lane]=v;
    GroupMemoryBarrierWithGroupSync();
    [unroll] for (uint j=GROUP/2;j>=1;j/=2) {
        if(lane<j) accum[lane]+=accum[lane+j];
        GroupMemoryBarrierWithGroupSync();
    }
    return accum[0];
}
double inner(double3 a, double3 b) {return a.x*b.x+a.y*b.y+a.z*b.z;}
double inv(double value) {
    // Shader model 5 does not require FP64 division. Scale before the
    // reciprocal estimate and refine in double precision to recover 53 bits.
    double scale = value < 1.0e-26L ? 1.0e30L : (value > 1.0e26L ? 1.0e-30L : 1.0L);
    double x = (double)(1.0f/(float)(value*scale))*scale;
    x = x * (2.0L - value * x);
    return x * (2.0L - value * x);
}
KERNEL
[numthreads(GROUP,1,1)]
void begin(uint3 idx:SV_DispatchThreadID, uint gi:SV_GroupIndex, uint3 g:SV_GroupID) {
    uint i=idx.x;
    double sum=0.0L;
    if(i<N) {
        double t=asdouble(interval.x,interval.y);
        double3 r=rhs[i];
        double d=inv(diag[i].x+t*diag[i].y);
        double3 p=r*d;
        D[i]=d;
        X[i]=0.0L;
        P[i]=p;
        R[i]=r;
        sum=inner(r,p);
    }
    sum = reduce(gi,sum);
    if(gi==0) partials[g.x]=sum;
}
double combine(uint gi){
    double sum=0.0L;
    for (uint j=gi;j<blocks;j+=GROUP) sum += partials[j];
    return reduce(gi,sum);
}
KERNEL
[numthreads(GROUP,1,1)]
void seed(uint gi:SV_GroupIndex) {
    double sum=combine(gi);
    if(gi==0) {
        state[0]=sum;
        state[1]=sum*1.0e-14L;
        state[2]=0.0L;
        state[3]=0.0L;
        state[4]=sum==0.0L?1.0L:0.0L;
    }
}
KERNEL
[numthreads(GROUP,1,1)]
void product(uint3 idx:SV_DispatchThreadID, uint gi:SV_GroupIndex, uint3 g:SV_GroupID) {
    uint i=idx.x;
    double sum=0.0L;
    if(i<N && state[4]==0.0L) {
        double t=asdouble(interval.x,interval.y);
        double3 p=P[i];
        double3 lp=0.0L;
        uint2 range=ranges[i];
        [loop] for(uint j=range.x;j<range.y;j++) {
            uint3 e=edges[j];
            lp+=(p-P[e.x])*asdouble(e.y,e.z);
        }
        double3 ap=p*diag[i].x+lp*t;
        AP[i]=ap;
        sum=inner(p,ap);
    }
    sum=reduce(gi,sum);
    if(gi==0) partials[g.x]=sum;
}
KERNEL
[numthreads(GROUP,1,1)]
void alpha(uint gi:SV_GroupIndex) {
    double sum=combine(gi);
    if (gi==0 && state[4]==0.0L) {
        if(sum>0.0L) state[2]=state[0]*inv(sum);
        else state[4]=-1.0L;
    }
}
KERNEL
[numthreads(GROUP,1,1)]
void residual(uint3 idx:SV_DispatchThreadID, uint gi:SV_GroupIndex, uint3 g:SV_GroupID) {
    uint i=idx.x;
    double sum=0.0L;
    if(i<N && state[4]==0.0L) {
        double a=state[2];
        double3 r=R[i]-AP[i]*a;
        X[i]=X[i]+P[i]*a;
        R[i]=r;
        sum=inner(r,r)*D[i];
    }
    sum=reduce(gi,sum);
    if (gi==0) partials[g.x]=sum;
}
KERNEL
[numthreads(GROUP,1,1)]
void beta(uint gi:SV_GroupIndex) {
    double next=combine(gi);
    if(gi==0 && state[4]==0.0L) {
        if(next <= state[1]) state[4]=1.0L;
        else state[3]=next*inv(state[0]);
        state[0]=next;
    }
}
KERNEL
[numthreads(GROUP,1,1)]
void direction(uint3 idx:SV_DispatchThreadID) {
    uint i=idx.x;
    if(i<N && state[4]==0.0L) P[i]=R[i]*D[i]+P[i]*state[3];
}
